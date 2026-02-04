use anyhow::Result;
use std::path::Path;
use std::process::Command;

use crate::util::claude_project_dir;

/// Build the context string to inject into Claude's prompt
pub fn build_context(project_path: Option<&Path>, user_prompt: &str) -> Result<String> {
    let mut context = String::new();

    if let Some(project) = project_path {
        // Working directory
        context.push_str(&format!(
            "Your working directory: {}\n\n",
            project.display()
        ));

        // Claude Code chat history location
        if let Some(claude_dir) = claude_project_dir(project) {
            context.push_str(&format!(
                "Claude Code chat history location:\n  {}\n\n",
                claude_dir.display()
            ));
        }

        // Git status
        if let Ok(git_status) = get_git_status(project) {
            if !git_status.trim().is_empty() {
                context.push_str("Git status:\n");
                context.push_str(&git_status);
                context.push_str("\n\n");
            }
        }

        // Recent commits
        if let Ok(git_log) = get_git_log(project, 10) {
            if !git_log.trim().is_empty() {
                context.push_str("Recent commits (last 10):\n");
                context.push_str(&git_log);
                context.push_str("\n\n");
            }
        }
    }

    // Only add separator if there's context above
    if !context.is_empty() {
        context.push_str("---\n");
        context.push_str(&format!("Task: {}", user_prompt));
    } else {
        context.push_str(user_prompt);
    }

    Ok(context)
}

/// Get git status for a project
fn get_git_status(project: &Path) -> Result<String> {
    let output = Command::new("git")
        .args(["status", "--short"])
        .current_dir(project)
        .output()?;

    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        Ok(String::new())
    }
}

/// Get recent git commits for a project
fn get_git_log(project: &Path, count: usize) -> Result<String> {
    let output = Command::new("git")
        .args(["log", "--oneline", &format!("-{}", count)])
        .current_dir(project)
        .output()?;

    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        Ok(String::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_context_no_project() {
        let context = build_context(None, "Hello world").unwrap();
        // When there's no project context, just the prompt is returned
        assert_eq!(context, "Hello world");
        assert!(!context.contains("working directory"));
    }
}
