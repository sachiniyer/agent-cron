use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Global configuration for agent-cron
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Path to the Claude CLI executable
    #[serde(default = "default_claude_path")]
    pub claude_path: String,

    /// Default timeout for job execution in seconds
    #[serde(default = "default_timeout")]
    pub default_timeout: u64,

    /// Default timezone for cron expressions
    #[serde(default = "default_timezone")]
    pub default_timezone: String,

    /// Log level (trace, debug, info, warn, error)
    #[serde(default = "default_log_level")]
    pub log_level: String,
}

fn default_claude_path() -> String {
    "claude".to_string()
}

fn default_timeout() -> u64 {
    300
}

fn default_timezone() -> String {
    "UTC".to_string()
}

fn default_log_level() -> String {
    "info".to_string()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            claude_path: default_claude_path(),
            default_timeout: default_timeout(),
            default_timezone: default_timezone(),
            log_level: default_log_level(),
        }
    }
}

impl Config {
    /// Load config from the default location (~/.agent-cron/config.yaml)
    pub fn load() -> Result<Self> {
        let config_path = Self::config_path()?;
        if config_path.exists() {
            let content = std::fs::read_to_string(&config_path)
                .with_context(|| format!("Failed to read config from {:?}", config_path))?;
            let config: Config = serde_yaml::from_str(&content)
                .with_context(|| "Failed to parse config.yaml")?;
            Ok(config)
        } else {
            Ok(Config::default())
        }
    }

    /// Save config to the default location
    #[allow(dead_code)]
    pub fn save(&self) -> Result<()> {
        let config_path = Self::config_path()?;
        if let Some(parent) = config_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let content = serde_yaml::to_string(self)?;
        std::fs::write(&config_path, content)?;
        Ok(())
    }

    /// Get the config file path
    pub fn config_path() -> Result<PathBuf> {
        Ok(Self::data_dir()?.join("config.yaml"))
    }

    /// Get the data directory (~/.agent-cron)
    pub fn data_dir() -> Result<PathBuf> {
        let home = dirs::home_dir().context("Could not find home directory")?;
        Ok(home.join(".agent-cron"))
    }

    /// Get the runs directory
    pub fn runs_dir() -> Result<PathBuf> {
        Ok(Self::data_dir()?.join("runs"))
    }

    /// Get the jobs.json path
    pub fn jobs_path() -> Result<PathBuf> {
        Ok(Self::data_dir()?.join("jobs.json"))
    }

    /// Get the daemon PID file path
    pub fn pid_path() -> Result<PathBuf> {
        Ok(Self::data_dir()?.join("daemon.pid"))
    }

    /// Get the daemon log file path
    pub fn daemon_log_path() -> Result<PathBuf> {
        Ok(Self::data_dir()?.join("daemon.log"))
    }
}
