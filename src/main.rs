mod chat;
mod cli;
mod config;
mod context;
mod daemon;
mod executor;
mod job;
mod keys;
mod scheduler;
mod store;
mod util;

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use clap::Parser;
use std::env;
use std::fs;
use std::path::PathBuf;
use tracing::Level;
use tracing_subscriber::FmtSubscriber;

use cli::{Cli, Commands};
use config::Config;
use job::{ExecutionMode, Job, Schedule};
use scheduler::update_next_run;
use store::JobStore;

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    // Set up logging
    let log_level = if cli.verbose {
        Level::DEBUG
    } else {
        Level::INFO
    };
    FmtSubscriber::builder()
        .with_max_level(log_level)
        .with_target(false)
        .init();

    let config = Config::load()?;

    // Default to chat if no command provided
    let command = cli.command.unwrap_or(Commands::Chat {
        new: cli.new,
        project: None,
    });

    match command {
        Commands::Add {
            name,
            cron,
            every,
            at,
            project,
            mode,
            session_id,
            prompt,
            timeout,
            timezone,
            delete_after,
            until_complete,
        } => {
            cmd_add(
                name,
                cron,
                every,
                at,
                project,
                mode,
                session_id,
                prompt,
                timeout,
                timezone,
                delete_after,
                until_complete,
                &config,
            )
            .await
        }

        Commands::List {
            project,
            enabled_only,
        } => cmd_list(project, enabled_only).await,

        Commands::Runs { job_id, limit } => cmd_runs(&job_id, limit).await,

        Commands::Run { job_id, force } => cmd_run(&job_id, force, &config).await,

        Commands::Enable { job_id } => cmd_enable(&job_id).await,

        Commands::Disable { job_id } => cmd_disable(&job_id).await,

        Commands::Remove { job_id } => cmd_remove(&job_id).await,

        Commands::Start { foreground } => cmd_start(foreground, config).await,

        Commands::Stop => cmd_stop().await,

        Commands::Status => cmd_status(&config).await,

        Commands::Chat { new, project } => cmd_chat(new, project, &config).await,

        Commands::Show { job_id } => cmd_show(&job_id).await,

        Commands::Edit {
            job_id,
            name,
            cron,
            every,
            prompt,
            timeout,
            mode,
            session_id,
        } => {
            cmd_edit(
                &job_id, name, cron, every, prompt, timeout, mode, session_id, &config,
            )
            .await
        }

        Commands::AddAnthropicKey {
            key,
            from_infisical,
            infisical_path,
        } => cmd_add_anthropic_key(key, from_infisical, &infisical_path).await,

        Commands::ShowKey => cmd_show_key().await,

        Commands::RemoveKey => cmd_remove_key().await,
    }
}

#[allow(clippy::too_many_arguments)]
async fn cmd_add(
    name: String,
    cron: Option<String>,
    every: Option<String>,
    at: Option<String>,
    project: Option<PathBuf>,
    mode: String,
    session_id: Option<String>,
    prompt: String,
    timeout: Option<u64>,
    timezone: Option<String>,
    delete_after: bool,
    until_complete: bool,
    config: &Config,
) -> Result<()> {
    // Parse schedule
    let schedule = if let Some(cron_expr) = cron {
        Schedule::Cron {
            cron: cron_expr,
            timezone,
        }
    } else if let Some(every_str) = every {
        let ms = util::parse_duration(&every_str).context("Invalid duration format for --every")?;
        Schedule::Every { every: ms }
    } else if let Some(at_str) = at {
        // Try parsing as relative time first, then as absolute
        let at_time = if let Some(time) = util::parse_relative_time(&at_str) {
            time
        } else {
            at_str
                .parse::<DateTime<Utc>>()
                .with_context(|| format!("Invalid time format for --at: {}", at_str))?
        };
        Schedule::At { at: at_time }
    } else {
        anyhow::bail!("Must specify --cron, --every, or --at");
    };

    // Parse execution mode
    let exec_mode = match mode.to_lowercase().as_str() {
        "resume" => ExecutionMode::Resume,
        "isolated" => ExecutionMode::Isolated,
        _ => anyhow::bail!("Invalid mode '{}', must be 'resume' or 'isolated'", mode),
    };

    // Generate ID from name
    let id = util::generate_id(&name);

    // Resolve project path
    let project_path = project
        .map(|p| {
            if p.is_absolute() {
                p
            } else {
                env::current_dir().unwrap_or_default().join(p)
            }
        })
        .or_else(|| {
            // Default to current directory if not a pure reminder
            if exec_mode == ExecutionMode::Resume || !delete_after {
                Some(env::current_dir().unwrap_or_default())
            } else {
                None
            }
        });

    // Create job
    let mut job = Job::new(id.clone(), name.clone(), schedule, prompt);

    if let Some(path) = project_path {
        job = job.with_project(path);
    }

    job = job.with_mode(exec_mode);

    if let Some(sid) = session_id {
        job = job.with_session_id(sid);
    }

    if let Some(t) = timeout {
        job = job.with_timeout(t);
    }

    if delete_after {
        job = job.with_delete_after_run();
    }

    if until_complete {
        job = job.with_until_complete();
    }

    // Calculate initial next_run
    update_next_run(&mut job, config)?;

    // Add to store
    let mut store = JobStore::load()?;
    store.add(job)?;
    store.save()?;

    println!("Added job '{}' (id: {})", name, id);
    if let Some(next) = store.get(&id).and_then(|j| j.next_run) {
        println!("Next run: {}", next);
    }

    Ok(())
}

async fn cmd_list(project: Option<PathBuf>, enabled_only: bool) -> Result<()> {
    let store = JobStore::load()?;

    let jobs: Vec<_> = if let Some(ref proj) = project {
        let proj_path = if proj.is_absolute() {
            proj.clone()
        } else {
            env::current_dir()?.join(proj)
        };
        store.jobs_for_project(&proj_path)
    } else {
        store.jobs.iter().collect()
    };

    let jobs: Vec<_> = if enabled_only {
        jobs.into_iter().filter(|j| j.enabled).collect()
    } else {
        jobs
    };

    if jobs.is_empty() {
        println!("No jobs found");
        return Ok(());
    }

    println!(
        "{:<20} {:<30} {:<10} {:<25}",
        "ID", "NAME", "STATUS", "NEXT RUN"
    );
    println!("{}", "-".repeat(85));

    for job in jobs {
        let status = if job.enabled { "enabled" } else { "disabled" };
        let next_run = job
            .next_run
            .map(|t| t.to_string())
            .unwrap_or_else(|| "-".to_string());

        println!(
            "{:<20} {:<30} {:<10} {:<25}",
            truncate(&job.id, 20),
            truncate(&job.name, 30),
            status,
            truncate(&next_run, 25),
        );
    }

    Ok(())
}

async fn cmd_runs(job_id: &str, limit: usize) -> Result<()> {
    let runs_dir = Config::runs_dir()?.join(job_id);

    if !runs_dir.exists() {
        println!("No runs found for job '{}'", job_id);
        return Ok(());
    }

    let mut entries: Vec<_> = fs::read_dir(&runs_dir)?
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.path()
                .extension()
                .map(|ext| ext == "log")
                .unwrap_or(false)
        })
        .collect();

    entries.sort_by_key(|e| std::cmp::Reverse(e.path()));
    entries.truncate(limit);

    if entries.is_empty() {
        println!("No runs found for job '{}'", job_id);
        return Ok(());
    }

    println!("Recent runs for '{}':", job_id);
    println!();

    for entry in entries {
        let path = entry.path();
        let filename = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();

        // Parse timestamp from filename (YYYY-MM-DD_HH-MM-SS)
        println!("  {} - {}", filename, path.display());
    }

    Ok(())
}

async fn cmd_run(job_id: &str, force: bool, config: &Config) -> Result<()> {
    let store = JobStore::load()?;
    let job = store
        .get(job_id)
        .with_context(|| format!("Job '{}' not found", job_id))?;

    if !job.enabled && !force {
        anyhow::bail!("Job '{}' is disabled. Use --force to run anyway.", job_id);
    }

    println!("Running job '{}'...", job.name);

    let result = executor::execute_job(job, config).await?;

    if result.success {
        println!("Job completed successfully in {:.2}s", result.duration_secs);
    } else {
        println!("Job failed after {:.2}s", result.duration_secs);
    }
    if result.task_complete {
        println!("Agent signaled: [TASK_COMPLETE]");
    }
    println!("Log: {}", result.log_path.display());

    // Update last_run and handle task completion
    let mut store = JobStore::load()?;
    if let Some(job) = store.get_mut(job_id) {
        job.last_run = Some(Utc::now());
        if job.until_complete && result.task_complete {
            println!("Disabling job (agent signaled completion)");
            job.enabled = false;
        } else {
            update_next_run(job, config)?;
        }
    }
    store.save()?;

    Ok(())
}

async fn cmd_enable(job_id: &str) -> Result<()> {
    let mut store = JobStore::load()?;
    let job = store
        .get_mut(job_id)
        .with_context(|| format!("Job '{}' not found", job_id))?;

    job.enabled = true;
    store.save()?;

    println!("Enabled job '{}'", job_id);
    Ok(())
}

async fn cmd_disable(job_id: &str) -> Result<()> {
    let mut store = JobStore::load()?;
    let job = store
        .get_mut(job_id)
        .with_context(|| format!("Job '{}' not found", job_id))?;

    job.enabled = false;
    store.save()?;

    println!("Disabled job '{}'", job_id);
    Ok(())
}

async fn cmd_remove(job_id: &str) -> Result<()> {
    let mut store = JobStore::load()?;
    let job = store.remove(job_id)?;
    store.save()?;

    println!("Removed job '{}' ({})", job.name, job_id);
    Ok(())
}

async fn cmd_start(foreground: bool, config: Config) -> Result<()> {
    if daemon::is_daemon_running()? {
        println!("Daemon is already running");
        return Ok(());
    }

    if foreground {
        println!("Starting daemon in foreground...");
        daemon::run_daemon(config).await?;
    } else {
        // Fork to background
        // For simplicity, we'll just suggest running with --foreground
        // or using systemd. A proper daemonization would use fork().
        println!("Starting daemon...");

        // Use nohup to run in background
        let exe = env::current_exe()?;
        let status = std::process::Command::new("nohup")
            .arg(&exe)
            .arg("start")
            .arg("--foreground")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();

        match status {
            Ok(_) => {
                // Wait a moment and check if it started
                tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;
                if daemon::is_daemon_running()? {
                    println!("Daemon started successfully");
                } else {
                    println!("Daemon may have failed to start. Check logs at:");
                    println!("  {}", Config::daemon_log_path()?.display());
                }
            }
            Err(e) => {
                anyhow::bail!(
                    "Failed to start daemon: {}. Try running with --foreground",
                    e
                );
            }
        }
    }

    Ok(())
}

async fn cmd_stop() -> Result<()> {
    if daemon::stop_daemon()? {
        println!("Daemon stopped");
    } else {
        println!("Daemon is not running");
    }
    Ok(())
}

async fn cmd_status(_config: &Config) -> Result<()> {
    // Daemon status
    if let Some(pid) = daemon::get_daemon_pid()? {
        println!("Daemon: running (PID {})", pid);
    } else {
        println!("Daemon: stopped");
    }

    println!();

    // Job status
    let store = JobStore::load()?;
    let enabled_count = store.jobs.iter().filter(|j| j.enabled).count();
    let total_count = store.jobs.len();

    println!("Jobs: {}/{} enabled", enabled_count, total_count);
    println!();

    // Next scheduled runs
    let mut upcoming: Vec<_> = store
        .jobs
        .iter()
        .filter(|j| j.enabled && j.next_run.is_some())
        .collect();
    upcoming.sort_by_key(|j| j.next_run);
    upcoming.truncate(5);

    if !upcoming.is_empty() {
        println!("Upcoming runs:");
        for job in upcoming {
            if let Some(next) = job.next_run {
                let duration = next - Utc::now();
                let in_str = format_duration(duration);
                println!(
                    "  {} - {} (in {})",
                    job.name,
                    next.format("%Y-%m-%d %H:%M"),
                    in_str
                );
            }
        }
    }

    Ok(())
}

async fn cmd_chat(new: bool, project: Option<PathBuf>, config: &Config) -> Result<()> {
    let project_path = project
        .or_else(|| env::current_dir().ok())
        .context("Could not determine project directory")?;

    let project_path = if project_path.is_absolute() {
        project_path
    } else {
        env::current_dir()?.join(project_path)
    };

    chat::start_chat(&project_path, new, config)
}

async fn cmd_show(job_id: &str) -> Result<()> {
    let store = JobStore::load()?;
    let job = store
        .get(job_id)
        .with_context(|| format!("Job '{}' not found", job_id))?;

    println!("Job: {}", job.name);
    println!("ID: {}", job.id);
    println!(
        "Status: {}",
        if job.enabled { "enabled" } else { "disabled" }
    );
    println!("Mode: {:?}", job.mode);

    if let Some(ref project) = job.project {
        println!("Project: {}", project.display());
    }

    if let Some(ref session_id) = job.session_id {
        println!("Session ID: {}", session_id);
    }

    println!();
    println!("Schedule:");
    match &job.schedule {
        Schedule::Cron { cron, timezone } => {
            println!("  Cron: {}", cron);
            if let Some(tz) = timezone {
                println!("  Timezone: {}", tz);
            }
        }
        Schedule::Every { every } => {
            println!("  Every: {}ms", every);
        }
        Schedule::At { at } => {
            println!("  At: {}", at);
        }
    }

    println!();
    println!("Prompt:");
    for line in job.prompt.lines() {
        println!("  {}", line);
    }

    if let Some(timeout) = job.timeout {
        println!();
        println!("Timeout: {}s", timeout);
    }

    if let Some(last_run) = job.last_run {
        println!();
        println!("Last run: {}", last_run);
    }

    if let Some(next_run) = job.next_run {
        println!("Next run: {}", next_run);
    }

    if job.delete_after_run {
        println!();
        println!("(Will be deleted after successful run)");
    }

    if job.until_complete {
        println!();
        println!("(Will disable when agent outputs [TASK_COMPLETE])");
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn cmd_edit(
    job_id: &str,
    name: Option<String>,
    cron: Option<String>,
    every: Option<String>,
    prompt: Option<String>,
    timeout: Option<u64>,
    mode: Option<String>,
    session_id: Option<String>,
    config: &Config,
) -> Result<()> {
    let mut store = JobStore::load()?;
    let job = store
        .get_mut(job_id)
        .with_context(|| format!("Job '{}' not found", job_id))?;

    if let Some(n) = name {
        job.name = n;
    }

    if let Some(cron_expr) = cron {
        job.schedule = Schedule::Cron {
            cron: cron_expr,
            timezone: None,
        };
    } else if let Some(every_str) = every {
        let ms = util::parse_duration(&every_str).context("Invalid duration format for --every")?;
        job.schedule = Schedule::Every { every: ms };
    }

    if let Some(p) = prompt {
        job.prompt = p;
    }

    if let Some(t) = timeout {
        job.timeout = Some(t);
    }

    if let Some(m) = mode {
        job.mode = match m.to_lowercase().as_str() {
            "resume" => ExecutionMode::Resume,
            "isolated" => ExecutionMode::Isolated,
            _ => anyhow::bail!("Invalid mode '{}', must be 'resume' or 'isolated'", m),
        };
    }

    if let Some(sid) = session_id {
        job.session_id = Some(sid);
    }

    // Recalculate next_run
    update_next_run(job, config)?;

    store.save()?;
    println!("Updated job '{}'", job_id);

    Ok(())
}

fn truncate(s: &str, max_len: usize) -> String {
    if s.len() <= max_len {
        s.to_string()
    } else {
        format!("{}...", &s[..max_len - 3])
    }
}

fn format_duration(duration: chrono::Duration) -> String {
    let total_secs = duration.num_seconds();
    if total_secs < 0 {
        return "overdue".to_string();
    }

    let days = total_secs / 86400;
    let hours = (total_secs % 86400) / 3600;
    let minutes = (total_secs % 3600) / 60;

    if days > 0 {
        format!("{}d {}h", days, hours)
    } else if hours > 0 {
        format!("{}h {}m", hours, minutes)
    } else if minutes > 0 {
        format!("{}m", minutes)
    } else {
        format!("{}s", total_secs)
    }
}

async fn cmd_add_anthropic_key(
    key: Option<String>,
    from_infisical: bool,
    infisical_path: &str,
) -> Result<()> {
    let api_key = if from_infisical {
        println!("Fetching key from Infisical...");
        keys::fetch_from_infisical(infisical_path)?
    } else if let Some(k) = key {
        k
    } else {
        // Read from stdin
        println!("Enter Anthropic API key:");
        let mut input = String::new();
        std::io::stdin().read_line(&mut input)?;
        input.trim().to_string()
    };

    if api_key.is_empty() {
        anyhow::bail!("API key cannot be empty");
    }

    if !api_key.starts_with("sk-ant-") {
        println!("Warning: Key doesn't start with 'sk-ant-', are you sure this is correct?");
    }

    keys::store_key(&api_key)?;
    println!("Anthropic API key stored successfully");
    println!("Key: {}", keys::mask_key(&api_key));

    Ok(())
}

async fn cmd_show_key() -> Result<()> {
    match keys::load_key()? {
        Some(key) => {
            println!("Stored Anthropic API key: {}", keys::mask_key(&key));
        }
        None => {
            println!("No Anthropic API key stored");
            println!("Use 'agent-cron add-anthropic-key' to add one");
        }
    }
    Ok(())
}

async fn cmd_remove_key() -> Result<()> {
    if keys::remove_key()? {
        println!("Anthropic API key removed");
    } else {
        println!("No API key was stored");
    }
    Ok(())
}
