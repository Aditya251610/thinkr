//! Execution Result Model — represents the outcome of executing a Goal or Task.
//! Used for analytics, monitoring, reasoning, and historical tracking.

use serde::{Serialize, Deserialize};
use uuid::Uuid;
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use tracing::{info, warn, error};

/// Defines the outcome type for an execution result.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ExecutionOutcome {
    Success,
    Failure,
    Partial,
    Skipped,
    Cancelled,
}

/// Captures metrics or performance data from task/goal execution.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExecutionMetrics {
    pub duration_secs: Option<i64>,
    pub retries: Option<u32>,
    pub cpu_usage: Option<f32>,
    pub memory_usage: Option<f32>,
    pub network_latency_ms: Option<u64>,
    pub custom: Option<HashMap<String, String>>,
}

/// Represents the result of executing a task or goal.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExecutionResult {
    /// Unique ID for this result.
    pub id: Uuid,
    /// The goal ID this result belongs to.
    pub goal_id: Uuid,
    /// The task ID, if applicable (None for goal-level results).
    pub task_id: Option<Uuid>,
    /// The overall outcome (Success, Failure, etc.)
    pub outcome: ExecutionOutcome,
    /// Optional human-readable message.
    pub message: Option<String>,
    /// Optional error detail if failed.
    pub error: Option<String>,
    /// Metrics and telemetry data.
    pub metrics: Option<ExecutionMetrics>,
    /// Timestamp when this result was recorded.
    pub timestamp: DateTime<Utc>,
    /// Additional metadata.
    pub metadata: Option<HashMap<String, String>>,
}

impl ExecutionResult {
    /// Create a new execution result for a goal or task.
    pub fn new(
        goal_id: Uuid,
        task_id: Option<Uuid>,
        outcome: ExecutionOutcome,
        message: Option<String>,
        error: Option<String>,
        metrics: Option<ExecutionMetrics>,
        metadata: Option<HashMap<String, String>>,
    ) -> Self {
        let id = Uuid::new_v4();
        let result = ExecutionResult {
            id,
            goal_id,
            task_id,
            outcome: outcome.clone(),
            message: message.clone(),
            error: error.clone(),
            metrics,
            timestamp: Utc::now(),
            metadata,
        };

        match outcome {
            ExecutionOutcome::Success => info!("✅ Execution succeeded: goal={goal_id} task={:?}", task_id),
            ExecutionOutcome::Failure => error!("❌ Execution failed: goal={goal_id} task={:?} | {:?}", task_id, error),
            ExecutionOutcome::Partial => warn!("⚠️ Partial success: goal={goal_id} task={:?}", task_id),
            ExecutionOutcome::Skipped => info!("⏭️ Skipped: goal={goal_id} task={:?}", task_id),
            ExecutionOutcome::Cancelled => warn!("🛑 Cancelled: goal={goal_id} task={:?}", task_id),
        };

        result
    }

    /// Convert the result to JSON for storage or transport.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(&self).unwrap_or_else(|_| "{}".to_string())
    }

    /// Parse an ExecutionResult from JSON.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str::<ExecutionResult>(json)
    }

    /// Check if the result represents success.
    pub fn is_success(&self) -> bool {
        matches!(self.outcome, ExecutionOutcome::Success)
    }

    /// Check if the result represents failure.
    pub fn is_failure(&self) -> bool {
        matches!(self.outcome, ExecutionOutcome::Failure)
    }

    /// Attach metrics after creation.
    pub fn attach_metrics(&mut self, metrics: ExecutionMetrics) {
        self.metrics = Some(metrics);
        info!("📈 Metrics attached for result {}", self.id);
    }

    /// Add custom metadata key/value.
    pub fn add_metadata(&mut self, key: &str, value: &str) {
        let map = self.metadata.get_or_insert_with(HashMap::new);
        map.insert(key.to_string(), value.to_string());
        info!("🧩 Metadata added for result {}: {} = {}", self.id, key, value);
    }

    /// Validate that the result contains all required information.
    pub fn validate(&self) -> Result<(), String> {
        if self.goal_id == Uuid::nil() {
            return Err("Goal ID cannot be nil".into());
        }
        if matches!(self.outcome, ExecutionOutcome::Failure) && self.error.is_none() {
            return Err("Failure result must include error details".into());
        }
        Ok(())
    }

    /// Create a derived event for the NeuralBus from this result.
    pub fn to_event_json(&self) -> String {
        serde_json::json!({
            "id": self.id,
            "goal_id": self.goal_id,
            "task_id": self.task_id,
            "outcome": format!("{:?}", self.outcome),
            "message": self.message,
            "timestamp": self.timestamp.to_rfc3339(),
        })
        .to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_success_result() {
        let goal_id = Uuid::new_v4();
        let metrics = ExecutionMetrics {
            duration_secs: Some(12),
            retries: Some(1),
            cpu_usage: Some(0.12),
            memory_usage: Some(80.5),
            network_latency_ms: Some(42),
            custom: None,
        };

        let result = ExecutionResult::new(
            goal_id,
            None,
            ExecutionOutcome::Success,
            Some("Goal executed successfully".into()),
            None,
            Some(metrics.clone()),
            None,
        );

        assert!(result.is_success());
        assert!(result.validate().is_ok());
        assert!(result.metrics.is_some());
    }

    #[test]
    fn test_failure_requires_error() {
        let goal_id = Uuid::new_v4();
        let res = ExecutionResult::new(
            goal_id,
            None,
            ExecutionOutcome::Failure,
            None,
            Some("Network timeout".into()),
            None,
            None,
        );
        assert!(res.validate().is_ok());
    }

    #[test]
    fn test_metadata_and_json_roundtrip() {
        let goal_id = Uuid::new_v4();
        let mut res = ExecutionResult::new(
            goal_id,
            None,
            ExecutionOutcome::Partial,
            Some("Partial deployment".into()),
            None,
            None,
            None,
        );

        res.add_metadata("node", "alpha");
        let json = res.to_json();
        let parsed = ExecutionResult::from_json(&json).unwrap();
        assert_eq!(parsed.goal_id, goal_id);
        assert_eq!(parsed.metadata.unwrap().get("node"), Some(&"alpha".to_string()));
    }

    #[test]
    fn test_to_event_json_format() {
        let goal_id = Uuid::new_v4();
        let res = ExecutionResult::new(
            goal_id,
            None,
            ExecutionOutcome::Success,
            Some("All tasks done".into()),
            None,
            None,
            None,
        );
        let event_json = res.to_event_json();
        assert!(event_json.contains("outcome"));
    }
}
