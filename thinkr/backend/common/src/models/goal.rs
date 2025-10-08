//! Goal model — defines Thinkr’s core cognitive unit.
//! Handles goal lifecycle, context propagation, validation,
//! serialization, and safe state transitions across services.

use std::collections::HashMap;
use uuid::Uuid;
use chrono::{DateTime, Utc};
use serde::{Serialize, Deserialize};
use tracing::{info, warn, error};

/// Represents the type/category of the goal (AI-driven context)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum GoalType {
    Analysis,
    Automation,
    Deployment,
    Monitoring,
    Optimization,
    Custom(String),
}

/// Represents the importance level of the goal
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Ord, PartialOrd)]
pub enum Priority {
    Low,
    Medium,
    High,
    Critical,
}

/// Represents the current lifecycle state of the goal
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum GoalStatus {
    Pending,
    Planning,
    Executing,
    Reasoning,
    Completed,
    Failed(String),
    Cancelled,
}

/// The core data structure representing an intelligent system goal
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Goal {
    pub id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub goal_type: GoalType,
    pub priority: Priority,
    pub created_at: DateTime<Utc>,
    pub status: GoalStatus,
    pub context: Option<HashMap<String, String>>,
}

impl Goal {
    /// Creates a new goal with metadata and default status `Pending`
    pub fn new(
        title: &str,
        description: Option<String>,
        goal_type: GoalType,
        priority: Priority,
        context: Option<HashMap<String, String>>,
    ) -> Self {
        let id = Uuid::new_v4();
        info!("🧠 New goal created: {title} (id={id})");

        Goal {
            id,
            title: title.to_string(),
            description,
            goal_type,
            priority,
            created_at: Utc::now(),
            status: GoalStatus::Pending,
            context,
        }
    }

    /// Validates if a lifecycle transition is allowed
    fn transition_valid(&self, new_status: &GoalStatus) -> bool {
        match self.status {
            GoalStatus::Pending => matches!(
                new_status,
                GoalStatus::Planning | GoalStatus::Cancelled
            ),
            GoalStatus::Planning => matches!(
                new_status,
                GoalStatus::Executing | GoalStatus::Failed(_) | GoalStatus::Cancelled
            ),
            GoalStatus::Executing => matches!(
                new_status,
                GoalStatus::Reasoning | GoalStatus::Failed(_) | GoalStatus::Cancelled
            ),
            GoalStatus::Reasoning => matches!(
                new_status,
                GoalStatus::Completed | GoalStatus::Failed(_) | GoalStatus::Cancelled
            ),
            GoalStatus::Completed | GoalStatus::Failed(_) | GoalStatus::Cancelled => false,
        }
    }

    /// Safely updates the goal’s status only if transition is valid
    pub fn update_status(&mut self, new_status: GoalStatus) -> Result<(), String> {
        if self.transition_valid(&new_status) {
            let old = format!("{:?}", self.status);
            self.status = new_status.clone();
            info!("✅ Goal {} transitioned: {} → {:?}", self.id, old, new_status);
            Ok(())
        } else {
            let msg = format!("⚠️ Invalid transition: {:?} → {:?}", self.status, new_status);
            warn!("{}", msg);
            Err(msg)
        }
    }

    /// Inserts or updates a context key/value pair
    pub fn set_context(&mut self, key: &str, value: &str) {
        let ctx = self.context.get_or_insert_with(HashMap::new);
        ctx.insert(key.to_string(), value.to_string());
        info!("🧩 Context updated for goal {}: {} = {}", self.id, key, value);
    }

    /// Retrieves a context value by key
    pub fn get_context_value(&self, key: &str) -> Option<String> {
        self.context.as_ref()?.get(key).cloned()
    }

    /// Removes a key from context if it exists
    pub fn remove_context_key(&mut self, key: &str) {
        if let Some(ctx) = self.context.as_mut() {
            ctx.remove(key);
            info!("🗑️ Context key removed for goal {}: {}", self.id, key);
        }
    }

    /// Converts the goal into a JSON string (for APIs or NeuralBus)
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(&self).unwrap_or_else(|_| "{}".to_string())
    }

    /// Parses a JSON string into a Goal object
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str::<Goal>(json)
    }

    /// Validates goal fields before processing
    pub fn validate(&self) -> Result<(), String> {
        if self.title.trim().is_empty() {
            return Err("Goal title cannot be empty".into());
        }
        if let Some(desc) = &self.description {
            if desc.len() > 500 {
                return Err("Description too long (max 500 chars)".into());
            }
        }
        Ok(())
    }

    /// Returns `true` if goal completed successfully
    pub fn is_completed(&self) -> bool {
        matches!(self.status, GoalStatus::Completed)
    }

    /// Returns `true` if goal failed
    pub fn has_failed(&self) -> bool {
        matches!(self.status, GoalStatus::Failed(_))
    }

    /// Returns `true` if goal is still in progress
    pub fn is_active(&self) -> bool {
        matches!(
            self.status,
            GoalStatus::Pending | GoalStatus::Planning | GoalStatus::Executing | GoalStatus::Reasoning
        )
    }

    /// Returns age of goal in seconds
    pub fn age_in_seconds(&self) -> i64 {
        (Utc::now() - self.created_at).num_seconds()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_goal_creation() {
        let g = Goal::new("Deploy API", None, GoalType::Deployment, Priority::High, None);
        assert_eq!(g.status, GoalStatus::Pending);
    }

    #[test]
    fn test_valid_transition() {
        let mut g = Goal::new("Plan Infra", None, GoalType::Automation, Priority::Medium, None);
        assert!(g.update_status(GoalStatus::Planning).is_ok());
        assert!(g.update_status(GoalStatus::Executing).is_ok());
    }

    #[test]
    fn test_invalid_transition() {
        let mut g = Goal::new("Invalid Jump", None, GoalType::Monitoring, Priority::Low, None);
        g.update_status(GoalStatus::Planning).unwrap();
        let result = g.update_status(GoalStatus::Completed);
        assert!(result.is_err());
    }

    #[test]
    fn test_context_ops() {
        let mut g = Goal::new("CtxGoal", None, GoalType::Analysis, Priority::Low, None);
        g.set_context("node", "alpha");
        assert_eq!(g.get_context_value("node"), Some("alpha".to_string()));
        g.remove_context_key("node");
        assert!(g.get_context_value("node").is_none());
    }

    #[test]
    fn test_serialization_roundtrip() {
        let g = Goal::new("SerGoal", None, GoalType::Monitoring, Priority::High, None);
        let json = g.to_json();
        let g2 = Goal::from_json(&json).unwrap();
        assert_eq!(g.id, g2.id);
    }
}
