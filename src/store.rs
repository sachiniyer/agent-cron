use crate::config::Config;
use crate::job::Job;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// Container for all jobs, stored in jobs.json
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct JobStore {
    pub jobs: Vec<Job>,
}

impl JobStore {
    /// Load jobs from the default location
    pub fn load() -> Result<Self> {
        let path = Config::jobs_path()?;
        Self::load_from(&path)
    }

    /// Load jobs from a specific path
    pub fn load_from(path: &Path) -> Result<Self> {
        if path.exists() {
            let content = fs::read_to_string(path)
                .with_context(|| format!("Failed to read jobs from {:?}", path))?;
            let store: JobStore =
                serde_json::from_str(&content).with_context(|| "Failed to parse jobs.json")?;
            Ok(store)
        } else {
            Ok(JobStore::default())
        }
    }

    /// Save jobs to the default location
    pub fn save(&self) -> Result<()> {
        let path = Config::jobs_path()?;
        self.save_to(&path)
    }

    /// Save jobs to a specific path
    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let content = serde_json::to_string_pretty(self)?;
        fs::write(path, content)?;
        Ok(())
    }

    /// Add a job to the store
    pub fn add(&mut self, job: Job) -> Result<()> {
        if self.jobs.iter().any(|j| j.id == job.id) {
            anyhow::bail!("Job with ID '{}' already exists", job.id);
        }
        self.jobs.push(job);
        Ok(())
    }

    /// Remove a job by ID
    pub fn remove(&mut self, id: &str) -> Result<Job> {
        let pos = self
            .jobs
            .iter()
            .position(|j| j.id == id)
            .with_context(|| format!("Job '{}' not found", id))?;
        Ok(self.jobs.remove(pos))
    }

    /// Get a job by ID
    pub fn get(&self, id: &str) -> Option<&Job> {
        self.jobs.iter().find(|j| j.id == id)
    }

    /// Get a mutable reference to a job by ID
    pub fn get_mut(&mut self, id: &str) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|j| j.id == id)
    }

    /// Get all enabled jobs
    #[allow(dead_code)]
    pub fn enabled_jobs(&self) -> impl Iterator<Item = &Job> {
        self.jobs.iter().filter(|j| j.enabled)
    }

    /// Get jobs for a specific project
    pub fn jobs_for_project(&self, project: &Path) -> Vec<&Job> {
        self.jobs
            .iter()
            .filter(|j| j.project.as_ref().map(|p| p == project).unwrap_or(false))
            .collect()
    }

    /// Build an index of jobs by ID for efficient lookup
    #[allow(dead_code)]
    pub fn build_index(&self) -> HashMap<&str, &Job> {
        self.jobs.iter().map(|j| (j.id.as_str(), j)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::Schedule;
    use chrono::Utc;

    #[test]
    fn test_add_and_get() {
        let mut store = JobStore::default();
        let job = Job::new(
            "test-job".to_string(),
            "Test Job".to_string(),
            Schedule::At { at: Utc::now() },
            "Hello".to_string(),
        );
        store.add(job).unwrap();

        assert!(store.get("test-job").is_some());
        assert!(store.get("nonexistent").is_none());
    }

    #[test]
    fn test_duplicate_id() {
        let mut store = JobStore::default();
        let job1 = Job::new(
            "test".to_string(),
            "Test 1".to_string(),
            Schedule::At { at: Utc::now() },
            "Hello".to_string(),
        );
        let job2 = Job::new(
            "test".to_string(),
            "Test 2".to_string(),
            Schedule::At { at: Utc::now() },
            "World".to_string(),
        );

        store.add(job1).unwrap();
        assert!(store.add(job2).is_err());
    }
}
