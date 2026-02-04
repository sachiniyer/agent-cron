use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use croner::Cron;
use tracing::debug;

use crate::config::Config;
use crate::job::{Job, Schedule};

/// Calculate the next run time for a job
pub fn next_run_time(job: &Job, config: &Config) -> Result<Option<DateTime<Utc>>> {
    match &job.schedule {
        Schedule::Cron { cron, timezone } => {
            let tz_str = timezone.as_deref().unwrap_or(&config.default_timezone);
            let tz: Tz = tz_str
                .parse()
                .with_context(|| format!("Invalid timezone: {}", tz_str))?;

            let cron_expr = Cron::new(cron)
                .parse()
                .map_err(|e| anyhow::anyhow!("Invalid cron expression '{}': {}", cron, e))?;

            // Get current time in the specified timezone
            let now_local = Utc::now().with_timezone(&tz);

            // Find next occurrence
            let next_local = cron_expr
                .find_next_occurrence(&now_local, false)
                .map_err(|e| anyhow::anyhow!("Failed to find next occurrence: {}", e))?;

            Ok(Some(next_local.with_timezone(&Utc)))
        }

        Schedule::Every { every } => {
            // For interval schedules, calculate from last run or now
            let base = job.last_run.unwrap_or_else(Utc::now);
            let duration = chrono::Duration::milliseconds(*every as i64);
            let next = base + duration;

            // If next is in the past, calculate from now
            if next < Utc::now() {
                Ok(Some(Utc::now() + duration))
            } else {
                Ok(Some(next))
            }
        }

        Schedule::At { at } => {
            // One-shot schedule
            if *at > Utc::now() {
                Ok(Some(*at))
            } else {
                // Already passed
                Ok(None)
            }
        }
    }
}

/// Check if a job should run now (within a tolerance window)
pub fn should_run_now(job: &Job, tolerance_secs: i64) -> bool {
    if !job.enabled {
        return false;
    }

    if let Some(next_run) = job.next_run {
        let now = Utc::now();
        let diff = (next_run - now).num_seconds();
        // Run if we're within the tolerance window (past or slightly future)
        diff <= tolerance_secs && diff > -60 // Don't run if more than 60s overdue
    } else {
        false
    }
}

/// Update a job's next_run time
pub fn update_next_run(job: &mut Job, config: &Config) -> Result<()> {
    match next_run_time(job, config)? {
        Some(next) => {
            debug!(job_id = %job.id, next = %next, "Updated next run time");
            job.next_run = Some(next);
        }
        None => {
            debug!(job_id = %job.id, "No next run time (schedule exhausted or in past)");
            job.next_run = None;
        }
    }
    Ok(())
}

/// Get all jobs sorted by next run time
pub fn jobs_by_next_run(jobs: &[Job]) -> Vec<&Job> {
    let mut sorted: Vec<_> = jobs
        .iter()
        .filter(|j| j.enabled && j.next_run.is_some())
        .collect();
    sorted.sort_by_key(|j| j.next_run);
    sorted
}

/// Calculate time until next job should run
#[allow(dead_code)]
pub fn time_until_next_job(jobs: &[Job]) -> Option<chrono::Duration> {
    jobs_by_next_run(jobs)
        .first()
        .and_then(|j| j.next_run)
        .map(|next| next - Utc::now())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::ExecutionMode;

    fn test_config() -> Config {
        Config {
            default_timezone: "UTC".to_string(),
            ..Config::default()
        }
    }

    #[test]
    fn test_cron_next_run() {
        let job = Job {
            id: "test".to_string(),
            name: "Test".to_string(),
            project: None,
            schedule: Schedule::Cron {
                cron: "* * * * *".to_string(), // Every minute
                timezone: Some("UTC".to_string()),
            },
            mode: ExecutionMode::Isolated,
            session_id: None,
            prompt: "test".to_string(),
            timeout: None,
            enabled: true,
            delete_after_run: false,
            until_complete: false,
            last_run: None,
            next_run: None,
        };

        let config = test_config();
        let next = next_run_time(&job, &config).unwrap();
        assert!(next.is_some());
        // Next occurrence should be within the next minute
        let diff = (next.unwrap() - Utc::now()).num_seconds();
        assert!(diff >= 0 && diff <= 60);
    }

    #[test]
    fn test_every_next_run() {
        let job = Job {
            id: "test".to_string(),
            name: "Test".to_string(),
            project: None,
            schedule: Schedule::Every { every: 3600000 }, // Every hour
            mode: ExecutionMode::Isolated,
            session_id: None,
            prompt: "test".to_string(),
            timeout: None,
            enabled: true,
            delete_after_run: false,
            until_complete: false,
            last_run: None,
            next_run: None,
        };

        let config = test_config();
        let next = next_run_time(&job, &config).unwrap();
        assert!(next.is_some());

        let next_time = next.unwrap();
        let diff = (next_time - Utc::now()).num_seconds();
        assert!(diff > 3500 && diff <= 3600); // Approximately 1 hour from now
    }

    #[test]
    fn test_at_future() {
        let future_time = Utc::now() + chrono::Duration::hours(1);
        let job = Job {
            id: "test".to_string(),
            name: "Test".to_string(),
            project: None,
            schedule: Schedule::At { at: future_time },
            mode: ExecutionMode::Isolated,
            session_id: None,
            prompt: "test".to_string(),
            timeout: None,
            enabled: true,
            delete_after_run: false,
            until_complete: false,
            last_run: None,
            next_run: None,
        };

        let config = test_config();
        let next = next_run_time(&job, &config).unwrap();
        assert_eq!(next, Some(future_time));
    }

    #[test]
    fn test_at_past() {
        let past_time = Utc::now() - chrono::Duration::hours(1);
        let job = Job {
            id: "test".to_string(),
            name: "Test".to_string(),
            project: None,
            schedule: Schedule::At { at: past_time },
            mode: ExecutionMode::Isolated,
            session_id: None,
            prompt: "test".to_string(),
            timeout: None,
            enabled: true,
            delete_after_run: false,
            until_complete: false,
            last_run: None,
            next_run: None,
        };

        let config = test_config();
        let next = next_run_time(&job, &config).unwrap();
        assert_eq!(next, None);
    }
}
