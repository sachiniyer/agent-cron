use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Execution mode for a job
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ExecutionMode {
    /// Resume an existing Claude session
    Resume,
    /// Run in isolation (fresh instance)
    #[default]
    Isolated,
}

/// Schedule specification for a job
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Schedule {
    /// Cron expression (e.g., "0 9 * * 1-5")
    Cron {
        cron: String,
        #[serde(default)]
        timezone: Option<String>,
    },
    /// Run every N milliseconds
    Every {
        every: u64,
    },
    /// Run at a specific time (one-shot)
    At {
        at: DateTime<Utc>,
    },
}

/// A scheduled job definition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    /// Unique identifier for the job
    pub id: String,

    /// Human-readable name
    pub name: String,

    /// Project directory (optional for reminders)
    #[serde(default)]
    pub project: Option<PathBuf>,

    /// When to run
    pub schedule: Schedule,

    /// Execution mode (resume or isolated)
    #[serde(default)]
    pub mode: ExecutionMode,

    /// Session ID for resume mode
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,

    /// The prompt to send to Claude
    pub prompt: String,

    /// Timeout in seconds
    #[serde(default)]
    pub timeout: Option<u64>,

    /// Whether the job is enabled
    #[serde(default = "default_enabled")]
    pub enabled: bool,

    /// Delete job after successful run (for one-shot jobs)
    #[serde(default)]
    pub delete_after_run: bool,

    /// Allow agent to self-terminate by outputting [TASK_COMPLETE]
    #[serde(default)]
    pub until_complete: bool,

    /// Last run timestamp
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run: Option<DateTime<Utc>>,

    /// Next scheduled run
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_run: Option<DateTime<Utc>>,
}

fn default_enabled() -> bool {
    true
}

impl Job {
    /// Create a new job with the given parameters
    pub fn new(id: String, name: String, schedule: Schedule, prompt: String) -> Self {
        Self {
            id,
            name,
            project: None,
            schedule,
            mode: ExecutionMode::Isolated,
            session_id: None,
            prompt,
            timeout: None,
            enabled: true,
            delete_after_run: false,
            until_complete: false,
            last_run: None,
            next_run: None,
        }
    }

    /// Set the project directory
    pub fn with_project(mut self, project: PathBuf) -> Self {
        self.project = Some(project);
        self
    }

    /// Set the execution mode
    pub fn with_mode(mut self, mode: ExecutionMode) -> Self {
        self.mode = mode;
        self
    }

    /// Set the session ID (for resume mode)
    pub fn with_session_id(mut self, session_id: String) -> Self {
        self.session_id = Some(session_id);
        self
    }

    /// Set the timeout
    pub fn with_timeout(mut self, timeout: u64) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// Mark as delete after run
    pub fn with_delete_after_run(mut self) -> Self {
        self.delete_after_run = true;
        self
    }

    /// Enable self-termination when agent outputs [TASK_COMPLETE]
    pub fn with_until_complete(mut self) -> Self {
        self.until_complete = true;
        self
    }
}
