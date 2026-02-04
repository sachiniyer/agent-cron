use anyhow::{Context, Result};
use chrono::{Local, Utc};
use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::time::{timeout, Duration};
use tracing::{debug, error, info, warn};

use crate::config::Config;
use crate::context::build_context;
use crate::job::{ExecutionMode, Job};
use crate::keys;

/// Marker that agent outputs to signal task completion
pub const TASK_COMPLETE_MARKER: &str = "[TASK_COMPLETE]";

/// Result of a job execution
#[derive(Debug)]
pub struct ExecutionResult {
    pub success: bool,
    #[allow(dead_code)]
    pub output: String,
    pub log_path: PathBuf,
    pub duration_secs: f64,
    /// True if agent signaled task completion
    pub task_complete: bool,
}

/// Execute a job and return the result
pub async fn execute_job(job: &Job, config: &Config) -> Result<ExecutionResult> {
    let start_time = std::time::Instant::now();

    // Create log directory for this job
    let log_dir = Config::runs_dir()?.join(&job.id);
    fs::create_dir_all(&log_dir)?;

    // Create log file with timestamp
    let timestamp = Local::now().format("%Y-%m-%d_%H-%M-%S");
    let log_path = log_dir.join(format!("{}.log", timestamp));
    let mut log_file = File::create(&log_path)?;

    // Build the context-enriched prompt
    let full_prompt = build_context(job.project.as_deref(), &job.prompt)?;

    // Log execution start
    writeln!(log_file, "=== Job: {} ===", job.name)?;
    writeln!(log_file, "Started: {}", Utc::now())?;
    writeln!(log_file, "Mode: {:?}", job.mode)?;
    if let Some(ref project) = job.project {
        writeln!(log_file, "Project: {}", project.display())?;
    }
    writeln!(log_file, "\n--- Prompt ---")?;
    writeln!(log_file, "{}", full_prompt)?;
    writeln!(log_file, "\n--- Output ---")?;

    info!(job_id = %job.id, "Executing job");
    debug!(prompt = %full_prompt, "Full prompt");

    // Build the claude command
    let mut cmd = Command::new(&config.claude_path);

    // Set working directory if project is specified
    if let Some(ref project) = job.project {
        cmd.current_dir(project);
    }

    // Add mode-specific arguments
    match job.mode {
        ExecutionMode::Resume => {
            if let Some(ref session_id) = job.session_id {
                cmd.arg("--resume").arg(session_id);
            } else {
                warn!(job_id = %job.id, "Resume mode but no session ID, falling back to isolated");
            }
        }
        ExecutionMode::Isolated => {
            // Fresh instance, no special args needed
        }
    }

    // Use --print for non-interactive execution
    cmd.arg("--print").arg(&full_prompt);

    // Set ANTHROPIC_API_KEY if stored
    if let Ok(Some(api_key)) = keys::load_key() {
        cmd.env("ANTHROPIC_API_KEY", api_key);
    }

    // Set up process
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());

    // Spawn the process
    let mut child = cmd
        .spawn()
        .with_context(|| format!("Failed to spawn claude at {}", config.claude_path))?;

    let stdout = child.stdout.take().expect("stdout should be captured");
    let stderr = child.stderr.take().expect("stderr should be captured");

    let mut stdout_reader = BufReader::new(stdout).lines();
    let mut stderr_reader = BufReader::new(stderr).lines();

    let mut output = String::new();

    // Determine timeout
    let timeout_secs = job.timeout.unwrap_or(config.default_timeout);
    let timeout_duration = Duration::from_secs(timeout_secs);

    // Read output with timeout
    let read_result = timeout(timeout_duration, async {
        loop {
            tokio::select! {
                line = stdout_reader.next_line() => {
                    match line {
                        Ok(Some(line)) => {
                            writeln!(log_file, "{}", line)?;
                            output.push_str(&line);
                            output.push('\n');
                        }
                        Ok(None) => break,
                        Err(e) => {
                            error!("Error reading stdout: {}", e);
                            break;
                        }
                    }
                }
                line = stderr_reader.next_line() => {
                    match line {
                        Ok(Some(line)) => {
                            writeln!(log_file, "[stderr] {}", line)?;
                            output.push_str("[stderr] ");
                            output.push_str(&line);
                            output.push('\n');
                        }
                        Ok(None) => {}
                        Err(e) => {
                            error!("Error reading stderr: {}", e);
                        }
                    }
                }
            }
        }
        Ok::<_, anyhow::Error>(())
    })
    .await;

    let success = match read_result {
        Ok(Ok(())) => {
            // Wait for process to complete
            match child.wait().await {
                Ok(status) => status.success(),
                Err(e) => {
                    error!("Error waiting for process: {}", e);
                    false
                }
            }
        }
        Ok(Err(e)) => {
            error!("Error during execution: {}", e);
            writeln!(log_file, "\n[Error] {}", e)?;
            // Kill the process if still running
            let _ = child.kill().await;
            false
        }
        Err(_) => {
            // Timeout
            warn!(job_id = %job.id, timeout_secs, "Job timed out");
            writeln!(
                log_file,
                "\n[Timeout] Job exceeded {} seconds",
                timeout_secs
            )?;
            // Kill the process
            let _ = child.kill().await;
            false
        }
    };

    let duration = start_time.elapsed();

    // Check if agent signaled task completion
    let task_complete = output.contains(TASK_COMPLETE_MARKER);

    writeln!(log_file, "\n--- End ---")?;
    writeln!(log_file, "Completed: {}", Utc::now())?;
    writeln!(log_file, "Duration: {:.2}s", duration.as_secs_f64())?;
    writeln!(log_file, "Success: {}", success)?;
    if task_complete {
        writeln!(log_file, "Task Complete: agent signaled completion")?;
    }

    info!(
        job_id = %job.id,
        success,
        task_complete,
        duration_secs = duration.as_secs_f64(),
        "Job execution completed"
    );

    Ok(ExecutionResult {
        success,
        output,
        log_path,
        duration_secs: duration.as_secs_f64(),
        task_complete,
    })
}
