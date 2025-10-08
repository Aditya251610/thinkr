//! Cognitive Event Model — the communication backbone of Thinkr.
//! Each event represents a change or signal between services (Planner, Executor, Monitor, etc.).
//! Provides structured logging, serialization, and validation.

use serde::{Serialize, Deserialize};
use uuid::Uuid;
use chrono::{DateTime, Utc};
use tracing::{info, warn, error};

/// The origin or source service that generated this event.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum EventSource {
    ApiGateway,
    PlannerService,
    ExecutorService,
    ReasonerService,
    MonitorService,
    AgentService,
    KernelService,
    Custom(String),
}

/// The type of cognitive event being emitted.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum CognitiveEventType {
    GoalCreated,
    GoalUpdated,
    GoalCompleted,
    GoalFailed,
    GoalCancelled,

    TaskCreated,
    TaskStarted,
    TaskCompleted,
    TaskFailed,
    TaskSkipped,
    TaskCancelled,

    ResultGenerated,
    SystemAlert,
    MetricUpdate,
    Heartbeat,
    Custom(String),
}

/// Represents a Thinkr cognitive event flowing through the system.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CognitiveEvent {
    /// Unique ID for this event.
    pub id: Uuid,
    /// The originating service or subsystem.
    pub source: EventSource,
    /// The type/category of event.
    pub event_type: CognitiveEventType,
    /// The entity (Goal, Task, etc.) this event refers to.
    pub entity_id: Uuid,
    /// Optional parent goal for hierarchical tracking.
    pub goal_id: Option<Uuid>,
    /// JSON payload with event data or metadata.
    pub payload: Option<String>,
    /// Timestamp for when the event was generated.
    pub timestamp: DateTime<Utc>,
    /// Optional correlation ID for tracing across services.
    pub trace_id: Option<String>,
    /// Severity or priority level (for alerts or analysis).
    pub severity: Option<EventSeverity>,
}

/// Represents severity levels for event alerts or system states.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum EventSeverity {
    Info,
    Warning,
    Error,
    Critical,
}

impl CognitiveEvent {
    /// Creates a new cognitive event with metadata and timestamp.
    pub fn new(
        event_type: CognitiveEventType,
        source: EventSource,
        entity_id: Uuid,
        goal_id: Option<Uuid>,
        payload: Option<String>,
        severity: Option<EventSeverity>,
    ) -> Self {
        let id = Uuid::new_v4();
        let event = CognitiveEvent {
            id,
            source: source.clone(),
            event_type: event_type.clone(),
            entity_id,
            goal_id,
            payload,
            timestamp: Utc::now(),
            trace_id: Some(Uuid::new_v4().to_string()),
            severity,
        };

        info!(
            "📡 Event created: {:?} from {:?} (entity={})",
            event_type, source, entity_id
        );
        event
    }

    /// Serialize the event into JSON for transport (Kafka, WebSocket, gRPC, etc.)
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(&self).unwrap_or_else(|_| "{}".to_string())
    }

    /// Deserialize JSON back into an event struct.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str::<CognitiveEvent>(json)
    }

    /// Print structured log for debugging or monitoring pipelines.
    pub fn trace_log(&self) {
        match self.severity {
            Some(EventSeverity::Error | EventSeverity::Critical) => {
                error!(
                    "🚨 [{}] {:?}: {:?} | source={:?} | entity={:?} | payload={:?}",
                    self.timestamp, self.severity, self.event_type, self.source, self.entity_id, self.payload
                )
            }
            Some(EventSeverity::Warning) => {
                warn!(
                    "⚠️ [{}] {:?}: {:?} | source={:?} | entity={:?}",
                    self.timestamp, self.severity, self.event_type, self.source, self.entity_id
                )
            }
            _ => {
                info!(
                    "ℹ️ [{}] {:?}: {:?} | source={:?} | entity={:?}",
                    self.timestamp, self.severity, self.event_type, self.source, self.entity_id
                )
            }
        }
    }

    /// Validate the event for mandatory fields.
    pub fn validate(&self) -> Result<(), String> {
        if self.entity_id == Uuid::nil() {
            return Err("Entity ID cannot be nil".to_string());
        }
        if matches!(self.event_type, CognitiveEventType::Custom(ref s) if s.trim().is_empty()) {
            return Err("Custom event type cannot be empty".to_string());
        }
        Ok(())
    }

    /// Returns true if event is of a specific type.
    pub fn is_type(&self, etype: &CognitiveEventType) -> bool {
        &self.event_type == etype
    }

    /// Attach additional payload data.
    pub fn attach_payload(&mut self, data: &str) {
        self.payload = Some(data.to_string());
        info!("🧠 Payload attached to event {}: {}", self.id, data);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_and_serialize_event() {
        let goal_id = Uuid::new_v4();
        let entity_id = Uuid::new_v4();

        let event = CognitiveEvent::new(
            CognitiveEventType::TaskStarted,
            EventSource::ExecutorService,
            entity_id,
            Some(goal_id),
            Some("{\"step\":1}".to_string()),
            Some(EventSeverity::Info),
        );

        assert!(event.validate().is_ok());
        let json = event.to_json();
        let parsed = CognitiveEvent::from_json(&json).unwrap();
        assert_eq!(parsed.entity_id, entity_id);
    }

    #[test]
    fn test_trace_log_behavior() {
        let e = CognitiveEvent::new(
            CognitiveEventType::GoalFailed,
            EventSource::ReasonerService,
            Uuid::new_v4(),
            None,
            Some("{\"error\":\"timeout\"}".to_string()),
            Some(EventSeverity::Error),
        );
        e.trace_log();
    }

    #[test]
    fn test_invalid_custom_event_validation() {
        let e = CognitiveEvent::new(
            CognitiveEventType::Custom("   ".to_string()),
            EventSource::Custom("external".to_string()),
            Uuid::new_v4(),
            None,
            None,
            None,
        );
        assert!(e.validate().is_err());
    }

    #[test]
    fn test_payload_attach() {
        let mut e = CognitiveEvent::new(
            CognitiveEventType::MetricUpdate,
            EventSource::MonitorService,
            Uuid::new_v4(),
            None,
            None,
            Some(EventSeverity::Info),
        );
        e.attach_payload("{\"metric\":\"cpu_usage\",\"value\":0.72}");
        assert!(e.payload.is_some());
    }
}
