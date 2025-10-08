//! neuralbus/src/message.rs
//!
//! Defines strongly-typed bus messages exchanged between services.
//! These are serialized before being sent through the NeuralBus.

use serde::{Deserialize, Serialize};
use common::models::{Goal, CognitiveEvent, ExecutionResult};

/// A higher-level structured representation of what the bus can carry.
/// Each variant maps to a logical "intent" in the Thinkr system.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MessageKind {
    GoalCreated(Goal),
    GoalUpdated { goal_id: String, status: String },
    CognitiveEvent(CognitiveEvent),
    ExecutionResult(ExecutionResult),
    Control { command: String },
}

impl MessageKind {
    /// Human-readable label for observability/logging.
    pub fn label(&self) -> &'static str {
        match self {
            MessageKind::GoalCreated(_) => "GoalCreated",
            MessageKind::GoalUpdated { .. } => "GoalUpdated",
            MessageKind::CognitiveEvent(_) => "CognitiveEvent",
            MessageKind::ExecutionResult(_) => "ExecutionResult",
            MessageKind::Control { .. } => "Control",
        }
    }
}

/// A wrapped message ready to go on the NeuralBus.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageEnvelope {
    pub id: String,
    pub kind: MessageKind,
    pub timestamp: String,
}

impl MessageEnvelope {
    pub fn new(kind: MessageKind) -> Self {
        use chrono::Utc;
        use uuid::Uuid;
        Self {
            id: Uuid::new_v4().to_string(),
            kind,
            timestamp: Utc::now().to_rfc3339(),
        }
    }
}
