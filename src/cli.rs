use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "agent-cron")]
#[command(about = "Per-project cron scheduler for Claude Code", long_about = None)]
#[command(version)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,

    /// Verbose output
    #[arg(short, long, global = true)]
    pub verbose: bool,

    /// Start a fresh session instead of resuming (for default chat)
    #[arg(long)]
    pub new: bool,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Add a new scheduled job
    Add {
        /// Job name
        #[arg(short, long)]
        name: String,

        /// Cron expression (e.g., "0 9 * * 1-5")
        #[arg(long, group = "schedule")]
        cron: Option<String>,

        /// Run every interval (e.g., "2h", "30m")
        #[arg(long, group = "schedule")]
        every: Option<String>,

        /// Run at a specific time (e.g., "30m", "2024-01-15T16:00:00Z")
        #[arg(long, group = "schedule")]
        at: Option<String>,

        /// Project directory (defaults to current directory)
        #[arg(short, long)]
        project: Option<PathBuf>,

        /// Execution mode: "resume" or "isolated"
        #[arg(short, long, default_value = "isolated")]
        mode: String,

        /// Session ID for resume mode
        #[arg(long)]
        session_id: Option<String>,

        /// The prompt to send to Claude
        #[arg(short = 'P', long)]
        prompt: String,

        /// Timeout in seconds
        #[arg(short, long)]
        timeout: Option<u64>,

        /// Timezone for cron expressions
        #[arg(long)]
        timezone: Option<String>,

        /// Delete job after successful run
        #[arg(long)]
        delete_after: bool,

        /// Run until agent outputs [TASK_COMPLETE] to signal it's done
        #[arg(long)]
        until_complete: bool,
    },

    /// List all jobs
    List {
        /// Filter by project directory
        #[arg(short, long)]
        project: Option<PathBuf>,

        /// Show only enabled jobs
        #[arg(long)]
        enabled_only: bool,
    },

    /// Show run history for a job
    Runs {
        /// Job ID
        job_id: String,

        /// Number of recent runs to show
        #[arg(short, long, default_value = "10")]
        limit: usize,
    },

    /// Manually trigger a job
    Run {
        /// Job ID
        job_id: String,

        /// Force run even if disabled
        #[arg(long)]
        force: bool,
    },

    /// Enable a job
    Enable {
        /// Job ID
        job_id: String,
    },

    /// Disable a job
    Disable {
        /// Job ID
        job_id: String,
    },

    /// Remove a job
    Remove {
        /// Job ID
        job_id: String,
    },

    /// Start the daemon
    Start {
        /// Run in foreground (don't daemonize)
        #[arg(long)]
        foreground: bool,
    },

    /// Stop the daemon
    Stop,

    /// Show daemon status and next scheduled runs
    Status,

    /// Start an interactive chat session
    Chat {
        /// Start a fresh session instead of resuming
        #[arg(long)]
        new: bool,

        /// Project directory (defaults to current directory)
        #[arg(short, long)]
        project: Option<PathBuf>,
    },

    /// Show job details
    Show {
        /// Job ID
        job_id: String,
    },

    /// Edit a job
    Edit {
        /// Job ID
        job_id: String,

        /// New name
        #[arg(long)]
        name: Option<String>,

        /// New cron expression
        #[arg(long)]
        cron: Option<String>,

        /// New interval
        #[arg(long)]
        every: Option<String>,

        /// New prompt
        #[arg(long)]
        prompt: Option<String>,

        /// New timeout
        #[arg(long)]
        timeout: Option<u64>,

        /// New execution mode
        #[arg(long)]
        mode: Option<String>,

        /// New session ID
        #[arg(long)]
        session_id: Option<String>,
    },

    /// Add or update the Anthropic API key
    #[command(name = "add-anthropic-key")]
    AddAnthropicKey {
        /// The API key (if not provided, will prompt or read from stdin)
        #[arg(long)]
        key: Option<String>,

        /// Read key from Infisical
        #[arg(long)]
        from_infisical: bool,

        /// Infisical path (default: /backend)
        #[arg(long, default_value = "/backend")]
        infisical_path: String,
    },

    /// Show the stored Anthropic API key (masked)
    #[command(name = "show-key")]
    ShowKey,

    /// Remove the stored Anthropic API key
    #[command(name = "remove-key")]
    RemoveKey,
}
