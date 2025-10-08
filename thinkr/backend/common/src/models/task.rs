//! Task model — represents an atomic executable unit derived from a Goal.
//! Handles lifecycle, timestamps, metadata, serialization, validation, and logging.

use std::collections::HashMap;
use chrono::{DateTime, Utc};
use uuid::Uuid;
use serde::{Serialize, Deserialize};
use tracing::{info, warn, error};

/// The type of the task — what kind of work this task represents.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum TaskType {
    Computation,
    NetworkRequest,
    DatabaseOperation,
    AIReasoning,
    ShellCommand,
    Custom(String),
}

/// The current lifecycle state of a Task.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum TaskStatus {
    Pending,
    Running,
    Success,
    Failed(String),
    Skipped,
    Cancelled,
}

/// Atomic task that belongs to a Goal.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Task {
    pub id: Uuid,
    pub goal_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub task_type: TaskType,
    pub status: TaskStatus,
    pub inputs: Option<HashMap<String, String>>,
    pub outputs: Option<HashMap<String, String>>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub error: Option<String>,
    pub metadata: Option<HashMap<String, String>>,
}

impl Task {
    /// Create a new Task attached to a goal.
    pub fn new(
        goal_id: Uuid,
        name: &str,
        description: Option<String>,
        task_type: TaskType,
        inputs: Option<HashMap<String, String>>,
        metadata: Option<HashMap<String, String>>,
    ) -> Self {
        let id = Uuid::new_v4();
        info!("🛠️  New task created: {} (id={}) for goal {}", name, id, goal_id);
        Task {
            id,
            goal_id,
            name: name.to_string(),
            description,
            task_type,
            status: TaskStatus::Pending,
            inputs,
            outputs: None,
            created_at: Utc::now(),
            started_at: None,
            completed_at: None,
            error: None,
            metadata,
        }
    }

    /// Internal: validate allowed status transition for a task.
    fn transition_valid(&self, new_status: &TaskStatus) -> bool {
        match &self.status {
            TaskStatus::Pending => matches!(new_status, TaskStatus::Running | TaskStatus::Cancelled | TaskStatus::Skipped),
            TaskStatus::Running => matches!(new_status, TaskStatus::Success | TaskStatus::Failed(_) | TaskStatus::Cancelled),
            TaskStatus::Success | TaskStatus::Failed(_) | TaskStatus::Skipped | TaskStatus::Cancelled => false,
        }
    }

    /// Start the task (sets `started_at` and status to `Running`).
    pub fn start(&mut self) -> Result<(), String> {
        let new_status = TaskStatus::Running;
        if self.transition_valid(&new_status) {
            self.started_at = Some(Utc::now());
            self.status = new_status;
            info!("▶️ Task {} started (goal={})", self.id, self.goal_id);
            Ok(())
        } else {
            let msg = format!("Invalid transition to Running from {:?}", self.status);
            warn!("{}", msg);
            Err(msg)
        }
    }

    /// Complete the task successfully, set outputs and `completed_at` timestamp.
    pub fn complete(&mut self, outputs: Option<HashMap<String, String>>) -> Result<(), String> {
        let new_status = TaskStatus::Success;
        if self.transition_valid(&new_status) {
            self.outputs = outputs;
            self.completed_at = Some(Utc::now());
            self.status = new_status;
            info!("✅ Task {} completed successfully (goal={})", self.id, self.goal_id);
            Ok(())
        } else {
            let msg = format!("Invalid transition to Success from {:?}", self.status);
            warn!("{}", msg);
            Err(msg)
        }
    }

    /// Mark task as failed and record an error message and completion timestamp.
    pub fn fail(&mut self, reason: &str) -> Result<(), String> {
        let new_status = TaskStatus::Failed(reason.to_string());
        if self.transition_valid(&new_status) {
            self.error = Some(reason.to_string());
            self.completed_at = Some(Utc::now());
            self.status = new_status.clone();
            error!("❌ Task {} failed: {} (goal={})", self.id, reason, self.goal_id);
            Ok(())
        } else {
            let msg = format!("Invalid transition to Failed from {:?}", self.status);
            warn!("{}", msg);
            Err(msg)
        }
    }

    /// Mark a pending task as skipped.
    pub fn skip(&mut self) -> Result<(), String> {
        let new_status = TaskStatus::Skipped;
        if self.transition_valid(&new_status) {
            self.completed_at = Some(Utc::now());
            self.status = new_status;
            info!("⏭️ Task {} skipped (goal={})", self.id, self.goal_id);
            Ok(())
        } else {
            let msg = format!("Invalid transition to Skipped from {:?}", self.status);
            warn!("{}", msg);
            Err(msg)
        }
    }

    /// Cancel a task (if allowed).
    pub fn cancel(&mut self) -> Result<(), String> {
        let new_status = TaskStatus::Cancelled;
        if self.transition_valid(&new_status) {
            self.completed_at = Some(Utc::now());
            self.status = new_status;
            info!("🛑 Task {} cancelled (goal={})", self.id, self.goal_id);
            Ok(())
        } else {
            let msg = format!("Invalid transition to Cancelled from {:?}", self.status);
            warn!("{}", msg);
            Err(msg)
        }
    }

    /// Compute duration between `started_at` and `completed_at` if available (seconds).
    pub fn duration_seconds(&self) -> Option<i64> {
        match (self.started_at, self.completed_at) {
            (Some(s), Some(c)) => Some((c - s).num_seconds()),
            (Some(s), None) => Some((Utc::now() - s).num_seconds()),
            _ => None,
        }
    }

    /// Add or update metadata key/value
    pub fn add_metadata(&mut self, key: &str, value: &str) {
        let meta = self.metadata.get_or_insert_with(HashMap::new);
        meta.insert(key.to_string(), value.to_string());
        info!("🧾 Metadata for task {}: {} = {}", self.id, key, value);
    }

    /// Get metadata value
    pub fn get_metadata_value(&self, key: &str) -> Option<String> {
        self.metadata.as_ref()?.get(key).cloned()
    }

    /// Clear a metadata key
    pub fn remove_metadata_key(&mut self, key: &str) {
        if let Some(meta) = self.metadata.as_mut() {
            meta.remove(key);
            info!("🧹 Metadata key removed for task {}: {}", self.id, key);
        }
    }

    /// Serialize to pretty JSON string
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(&self).unwrap_or_else(|_| "{}".to_string())
    }

    /// Deserialize from JSON string
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str::<Task>(json)
    }

    /// Basic validation (name not empty, created timestamps present)
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("Task name cannot be empty".into());
        }
        // Optionally validate other invariants
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_task_create_and_start_complete() {
        let goal_id = Uuid::new_v4();
        let mut t = Task::new(goal_id, "do work", None, TaskType::Computation, None, None);
        assert_eq!(t.status, TaskStatus::Pending);

        assert!(t.start().is_ok());
        assert_eq!(t.status, TaskStatus::Running);

        let mut outputs = HashMap::new();
        outputs.insert("result".to_string(), "ok".to_string());
        assert!(t.complete(Some(outputs)).is_ok());
        assert_eq!(t.status, TaskStatus::Success);
        assert!(t.completed_at.is_some());
    }

    #[test]
    fn test_invalid_transitions() {
        let goal_id = Uuid::new_v4();
        let mut t = Task::new(goal_id, "invalid", None, TaskType::NetworkRequest, None, None);

        // cannot go directly to Success from Pending
        assert!(t.complete(None).is_err());

        // start then fail is allowed
        assert!(t.start().is_ok());
        assert!(t.fail("timeout").is_ok());
        assert!(matches!(t.status, TaskStatus::Failed(_)));
    }

    #[test]
    fn test_metadata_and_duration() {
        let goal_id = Uuid::new_v4();
        let mut t = Task::new(goal_id, "meta", None, TaskType::ShellCommand, None, None);
        t.add_metadata("node", "alpha");
        assert_eq!(t.get_metadata_value("node"), Some("alpha".to_string()));
        t.remove_metadata_key("node");
        assert!(t.get_metadata_value("node").is_none());
    }

    #[test]
    fn test_serialization_roundtrip() {
        let goal_id = Uuid::new_v4();
        let t = Task::new(goal_id, "serialize", None, TaskType::DatabaseOperation, None, None);
        let json = t.to_json();
        let t2 = Task::from_json(&json).unwrap();
        assert_eq!(t.id, t2.id);
        assert_eq!(t.goal_id, t2.goal_id);
    }

    #[test]
    fn test_validate() {
        let goal_id = Uuid::new_v4();
        let t = Task::new(goal_id, "ok", None, TaskType::AIReasoning, None, None);
        assert!(t.validate().is_ok());
        let t_bad = Task::new(goal_id, "   ", None, TaskType::AIReasoning, None, None);
        assert!(t_bad.validate().is_err());
    }
}
