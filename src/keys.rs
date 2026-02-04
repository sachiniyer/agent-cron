use anyhow::{Context, Result};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use crate::config::Config;

/// Get the path to the API key file
fn key_file_path() -> Result<std::path::PathBuf> {
    Ok(Config::data_dir()?.join("anthropic_key"))
}

/// Store the Anthropic API key securely
pub fn store_key(key: &str) -> Result<()> {
    let path = key_file_path()?;

    // Ensure directory exists
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    // Write key
    fs::write(&path, key.trim())?;

    // Set permissions to 600 (owner read/write only)
    let mut perms = fs::metadata(&path)?.permissions();
    perms.set_mode(0o600);
    fs::set_permissions(&path, perms)?;

    Ok(())
}

/// Load the stored Anthropic API key
pub fn load_key() -> Result<Option<String>> {
    let path = key_file_path()?;
    if path.exists() {
        let key = fs::read_to_string(&path)?;
        let key = key.trim().to_string();
        if key.is_empty() {
            Ok(None)
        } else {
            Ok(Some(key))
        }
    } else {
        Ok(None)
    }
}

/// Remove the stored API key
pub fn remove_key() -> Result<bool> {
    let path = key_file_path()?;
    if path.exists() {
        fs::remove_file(&path)?;
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Mask an API key for display (show first 10 and last 4 chars)
pub fn mask_key(key: &str) -> String {
    if key.len() <= 14 {
        return "*".repeat(key.len());
    }
    format!("{}...{}", &key[..10], &key[key.len() - 4..])
}

/// Fetch API key from Infisical
pub fn fetch_from_infisical(path: &str) -> Result<String> {
    // Get environment variables for Infisical
    let project_id = std::env::var("INFISICAL_PROJECT_ID")
        .context("INFISICAL_PROJECT_ID environment variable not set")?;
    let env = std::env::var("INFISICAL_ENVIRONMENT").unwrap_or_else(|_| "dev".to_string());

    // Run infisical command
    let output = Command::new("infisical")
        .args([
            "secrets",
            "--projectId",
            &project_id,
            "--env",
            &env,
            "--path",
            path,
            "-o",
            "json",
        ])
        .output()
        .context("Failed to run infisical command")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("Infisical command failed: {}", stderr);
    }

    // Parse JSON output
    let stdout = String::from_utf8_lossy(&output.stdout);
    let secrets: serde_json::Value =
        serde_json::from_str(&stdout).context("Failed to parse Infisical output")?;

    // Find ANTHROPIC_API_KEY
    if let Some(arr) = secrets.as_array() {
        for secret in arr {
            if secret.get("secretKey").and_then(|v| v.as_str()) == Some("ANTHROPIC_API_KEY") {
                if let Some(value) = secret.get("secretValue").and_then(|v| v.as_str()) {
                    return Ok(value.to_string());
                }
            }
        }
    }

    anyhow::bail!("ANTHROPIC_API_KEY not found in Infisical at path {}", path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mask_key() {
        // Shows first 10 chars + ... + last 4 chars
        assert_eq!(mask_key("sk-ant-api03-abc123xyz"), "sk-ant-api...3xyz");
        assert_eq!(mask_key("short"), "*****");
    }
}
