use std::path::Path;

/// Sanitize a path for use in Claude's data directory
/// Converts `/home/siyer/projects/myapp` to `-home-siyer-projects-myapp`
pub fn sanitize_path(path: &Path) -> String {
    let path_str = path.to_string_lossy();
    path_str
        .chars()
        .map(|c| if c == '/' || c == '\\' { '-' } else { c })
        .collect::<String>()
        .trim_start_matches('-')
        .to_string()
}

/// Get the Claude data directory for a project
pub fn claude_project_dir(project_path: &Path) -> Option<std::path::PathBuf> {
    let home = dirs::home_dir()?;
    let sanitized = sanitize_path(project_path);
    Some(home.join(".claude").join("projects").join(sanitized))
}

/// Generate a simple ID from a name
pub fn generate_id(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c
            } else if c.is_whitespace() || c == '-' || c == '_' {
                '-'
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// Parse a duration string like "30m", "2h", "1d" into milliseconds
pub fn parse_duration(s: &str) -> Option<u64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }

    let (num_str, unit) = if s.ends_with("ms") {
        (&s[..s.len() - 2], "ms")
    } else if let Some(pos) = s.chars().position(|c| c.is_alphabetic()) {
        (&s[..pos], &s[pos..])
    } else {
        // Assume seconds if no unit
        (s, "s")
    };

    let num: u64 = num_str.trim().parse().ok()?;

    let multiplier = match unit.to_lowercase().as_str() {
        "ms" => 1,
        "s" | "sec" | "second" | "seconds" => 1000,
        "m" | "min" | "minute" | "minutes" => 60 * 1000,
        "h" | "hr" | "hour" | "hours" => 60 * 60 * 1000,
        "d" | "day" | "days" => 24 * 60 * 60 * 1000,
        "w" | "week" | "weeks" => 7 * 24 * 60 * 60 * 1000,
        _ => return None,
    };

    Some(num * multiplier)
}

/// Parse a relative time string like "30m" or "2h" into a DateTime
pub fn parse_relative_time(s: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    let duration_ms = parse_duration(s)?;
    let duration = chrono::Duration::milliseconds(duration_ms as i64);
    Some(chrono::Utc::now() + duration)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_sanitize_path() {
        assert_eq!(
            sanitize_path(&PathBuf::from("/home/siyer/projects/myapp")),
            "home-siyer-projects-myapp"
        );
        assert_eq!(
            sanitize_path(&PathBuf::from("/home/user/my-project")),
            "home-user-my-project"
        );
    }

    #[test]
    fn test_generate_id() {
        assert_eq!(generate_id("Morning Standup"), "morning-standup");
        assert_eq!(generate_id("Build Check"), "build-check");
        assert_eq!(generate_id("  multiple   spaces  "), "multiple-spaces");
    }

    #[test]
    fn test_parse_duration() {
        assert_eq!(parse_duration("30m"), Some(30 * 60 * 1000));
        assert_eq!(parse_duration("2h"), Some(2 * 60 * 60 * 1000));
        assert_eq!(parse_duration("1d"), Some(24 * 60 * 60 * 1000));
        assert_eq!(parse_duration("500ms"), Some(500));
        assert_eq!(parse_duration("60"), Some(60 * 1000)); // Default to seconds
        assert_eq!(parse_duration("invalid"), None);
    }
}
