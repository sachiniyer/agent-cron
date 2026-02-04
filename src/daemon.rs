use anyhow::Result;
use chrono::Utc;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use tokio::signal::unix::{signal, SignalKind};
use tokio::sync::mpsc;
use tokio::time::{interval, Duration};
use tracing::{error, info, warn};

use crate::config::Config;
use crate::executor::execute_job;
use crate::scheduler::{should_run_now, update_next_run};
use crate::store::JobStore;

/// Check if daemon is running
pub fn is_daemon_running() -> Result<bool> {
    let pid_path = Config::pid_path()?;
    if !pid_path.exists() {
        return Ok(false);
    }

    let mut pid_str = String::new();
    File::open(&pid_path)?.read_to_string(&mut pid_str)?;
    let pid: i32 = pid_str.trim().parse()?;

    // Check if process is running
    let proc_path = format!("/proc/{}", pid);
    Ok(Path::new(&proc_path).exists())
}

/// Get daemon PID if running
pub fn get_daemon_pid() -> Result<Option<i32>> {
    let pid_path = Config::pid_path()?;
    if !pid_path.exists() {
        return Ok(None);
    }

    let mut pid_str = String::new();
    File::open(&pid_path)?.read_to_string(&mut pid_str)?;
    let pid: i32 = pid_str.trim().parse()?;

    let proc_path = format!("/proc/{}", pid);
    if Path::new(&proc_path).exists() {
        Ok(Some(pid))
    } else {
        // Stale PID file, remove it
        let _ = fs::remove_file(&pid_path);
        Ok(None)
    }
}

/// Write PID file
fn write_pid_file() -> Result<()> {
    let pid_path = Config::pid_path()?;
    if let Some(parent) = pid_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let pid = std::process::id();
    fs::write(&pid_path, pid.to_string())?;
    Ok(())
}

/// Remove PID file
fn remove_pid_file() -> Result<()> {
    let pid_path = Config::pid_path()?;
    if pid_path.exists() {
        fs::remove_file(&pid_path)?;
    }
    Ok(())
}

/// Stop the daemon
pub fn stop_daemon() -> Result<bool> {
    if let Some(pid) = get_daemon_pid()? {
        // Send SIGTERM
        unsafe {
            if libc::kill(pid, libc::SIGTERM) == 0 {
                info!(pid, "Sent SIGTERM to daemon");

                // Wait for process to exit (up to 5 seconds)
                for _ in 0..50 {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    if libc::kill(pid, 0) != 0 {
                        // Process has exited
                        let _ = remove_pid_file();
                        return Ok(true);
                    }
                }

                // Force kill
                warn!(pid, "Daemon didn't stop gracefully, sending SIGKILL");
                libc::kill(pid, libc::SIGKILL);
                let _ = remove_pid_file();
                return Ok(true);
            }
        }
        Ok(false)
    } else {
        Ok(false)
    }
}

/// Run the daemon main loop
pub async fn run_daemon(config: Config) -> Result<()> {
    // Check if already running
    if is_daemon_running()? {
        anyhow::bail!("Daemon is already running");
    }

    // Write PID file
    write_pid_file()?;
    info!(pid = std::process::id(), "Daemon started");

    // Set up signal handlers
    let mut sigterm = signal(SignalKind::terminate())?;
    let mut sigint = signal(SignalKind::interrupt())?;
    let mut sighup = signal(SignalKind::hangup())?;

    // Channel for shutdown
    let (_shutdown_tx, mut shutdown_rx) = mpsc::channel::<()>(1);

    // Main scheduler loop
    let mut check_interval = interval(Duration::from_secs(10));

    // Load jobs and initialize next_run times
    let mut store = JobStore::load()?;
    for job in &mut store.jobs {
        if let Err(e) = update_next_run(job, &config) {
            warn!(job_id = %job.id, error = %e, "Failed to calculate next run time");
        }
    }
    store.save()?;

    loop {
        tokio::select! {
            _ = check_interval.tick() => {
                if let Err(e) = check_and_run_jobs(&config).await {
                    error!(error = %e, "Error checking jobs");
                }
            }
            _ = sigterm.recv() => {
                info!("Received SIGTERM, shutting down");
                break;
            }
            _ = sigint.recv() => {
                info!("Received SIGINT, shutting down");
                break;
            }
            _ = sighup.recv() => {
                info!("Received SIGHUP, reloading configuration");
                // Reload jobs
                if let Err(e) = reload_jobs(&config).await {
                    error!(error = %e, "Failed to reload jobs");
                }
            }
            _ = shutdown_rx.recv() => {
                info!("Received shutdown signal");
                break;
            }
        }
    }

    // Cleanup
    remove_pid_file()?;
    info!("Daemon stopped");
    Ok(())
}

/// Check all jobs and run any that are due
async fn check_and_run_jobs(config: &Config) -> Result<()> {
    let mut store = JobStore::load()?;
    let mut jobs_to_remove = Vec::new();

    for job in &mut store.jobs {
        if should_run_now(job, 10) {
            info!(job_id = %job.id, "Running scheduled job");

            // Execute the job
            match execute_job(job, config).await {
                Ok(result) => {
                    info!(
                        job_id = %job.id,
                        success = result.success,
                        duration = result.duration_secs,
                        log_path = %result.log_path.display(),
                        "Job completed"
                    );

                    // Update last_run
                    job.last_run = Some(Utc::now());

                    // Check if job should be deleted or disabled
                    if job.delete_after_run && result.success {
                        jobs_to_remove.push(job.id.clone());
                    } else if job.until_complete && result.task_complete {
                        // Agent signaled task completion - disable the job
                        info!(job_id = %job.id, "Agent signaled task complete, disabling job");
                        job.enabled = false;
                    } else {
                        // Calculate next run time
                        if let Err(e) = update_next_run(job, config) {
                            warn!(job_id = %job.id, error = %e, "Failed to update next run time");
                        }
                    }
                }
                Err(e) => {
                    error!(job_id = %job.id, error = %e, "Job execution failed");
                    // Still update last_run and next_run
                    job.last_run = Some(Utc::now());
                    if let Err(e) = update_next_run(job, config) {
                        warn!(job_id = %job.id, error = %e, "Failed to update next run time");
                    }
                }
            }
        }
    }

    // Remove completed one-shot jobs
    for id in jobs_to_remove {
        info!(job_id = %id, "Removing completed one-shot job");
        let _ = store.remove(&id);
    }

    // Save updated state
    store.save()?;
    Ok(())
}

/// Reload jobs from disk
async fn reload_jobs(config: &Config) -> Result<()> {
    let mut store = JobStore::load()?;

    // Recalculate next_run times
    for job in &mut store.jobs {
        if let Err(e) = update_next_run(job, config) {
            warn!(job_id = %job.id, error = %e, "Failed to calculate next run time");
        }
    }

    store.save()?;
    info!("Jobs reloaded");
    Ok(())
}
