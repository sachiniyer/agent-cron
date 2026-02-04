use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::config::Config;
use crate::util::sanitize_path;

/// Session tracking file for a project
fn session_file(project: &Path) -> Result<PathBuf> {
    let data_dir = Config::data_dir()?;
    let sanitized = sanitize_path(project);
    Ok(data_dir
        .join("sessions")
        .join(format!("{}.session", sanitized)))
}

/// Get the stored session ID for a project
pub fn get_session_id(project: &Path) -> Result<Option<String>> {
    let path = session_file(project)?;
    if path.exists() {
        let content = fs::read_to_string(&path)?;
        let session_id = content.trim().to_string();
        if session_id.is_empty() {
            Ok(None)
        } else {
            Ok(Some(session_id))
        }
    } else {
        Ok(None)
    }
}

/// Store a session ID for a project
#[allow(dead_code)]
pub fn set_session_id(project: &Path, session_id: &str) -> Result<()> {
    let path = session_file(project)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&path, session_id)?;
    Ok(())
}

/// Clear the session ID for a project
pub fn clear_session_id(project: &Path) -> Result<()> {
    let path = session_file(project)?;
    if path.exists() {
        fs::remove_file(&path)?;
    }
    Ok(())
}

/// Start an interactive chat session
pub fn start_chat(project: &Path, new_session: bool, config: &Config) -> Result<()> {
    let mut cmd = Command::new(&config.claude_path);
    cmd.current_dir(project);

    if !new_session {
        // Try to resume existing session
        if let Some(session_id) = get_session_id(project)? {
            cmd.arg("--resume").arg(&session_id);
            println!("Resuming session: {}", session_id);
        } else {
            println!("Starting new session for project: {}", project.display());
        }
    } else {
        // Clear any existing session
        clear_session_id(project)?;
        println!("Starting fresh session for project: {}", project.display());
    }

    // Run claude interactively
    let status = cmd
        .status()
        .with_context(|| format!("Failed to run claude at {}", config.claude_path))?;

    if !status.success() {
        anyhow::bail!("Claude exited with status: {}", status);
    }

    // Note: We'd need to capture the session ID from claude's output to save it.
    // For now, the user can use `claude --resume` manually or we can improve this later.

    Ok(())
}

/// List recent chat sessions for a project
#[allow(dead_code)]
pub fn list_sessions(project: &Path) -> Result<Vec<String>> {
    let claude_dir = crate::util::claude_project_dir(project)
        .context("Could not determine Claude project directory")?;

    if !claude_dir.exists() {
        return Ok(Vec::new());
    }

    let mut sessions = Vec::new();
    for entry in fs::read_dir(&claude_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().map(|e| e == "jsonl").unwrap_or(false) {
            if let Some(name) = path.file_stem() {
                sessions.push(name.to_string_lossy().to_string());
            }
        }
    }

    sessions.sort();
    Ok(sessions)
}
