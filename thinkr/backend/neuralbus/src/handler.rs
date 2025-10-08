//! neuralbus/src/handler.rs
//!
//! Core message handlers for NeuralBus.
//!
//! Each handler listens to messages from the BusController, performs logic,
//! and can emit new messages or updates via the bus.
//!
//! Handlers are modular and independent — they can be added, removed, or replaced dynamically.

use serde_json::json;
use tracing::{error, info, warn, instrument};

use crate::bus::BusMessage;
use crate::BusController;

/// Registers all built-in NeuralBus handlers (Planner, Executor, Logger).
///
/// This function wires up the default message-driven flow:
/// - 🧩 **Planner** reacts to `GoalSubmitted` and emits `GoalUpdate` tasks.
/// - ⚙️ **Executor** reacts to `GoalUpdate` and emits `ExecutionResult`.
/// - 📊 **Logger** observes all messages for auditing and debugging.
#[instrument(skip(controller))]
pub async fn register_default_handlers(controller: &BusController) {
    // 🧩 PLANNER HANDLER
    {
        let planner_controller = controller.clone();
        controller
            .spawn_handler("planner", move |msg| {
                let controller = planner_controller.clone();
                async move {
                    if let BusMessage::GoalSubmitted { goal_id, payload } = &*msg {
                        info!(%goal_id, ?payload, "🧩 Planner received new goal");

                        // Simulate breaking down the goal into sub-tasks
                        let subtasks = [
                            "Analyze requirements",
                            "Plan workflow",
                            "Assign agents",
                        ];

                        for task in subtasks {
                            let event = json!({
                                "goal_id": goal_id,
                                "task": task,
                                "status": "planned"
                            });

                            if let Err(e) = controller
                                .publish(BusMessage::GoalUpdate {
                                    goal_id: goal_id.clone(),
                                    payload: event,
                                })
                                .await
                            {
                                error!(error = %e, "❌ Planner failed to publish GoalUpdate");
                            }
                        }
                    }
                }
            })
            .await;
    }

    // ⚙️ EXECUTOR HANDLER
    {
        let executor_controller = controller.clone();
        controller
            .spawn_handler("executor", move |msg| {
                let controller = executor_controller.clone();
                async move {
                    if let BusMessage::GoalUpdate { goal_id, payload } = &*msg {
                        if let Some(task) = payload.get("task") {
                            info!(%goal_id, ?task, "⚙️ Executor received task for execution");

                            // Simulate task execution
                            let result = json!({
                                "goal_id": goal_id,
                                "task": task,
                                "status": "completed",
                                "duration_ms": 250
                            });

                            if let Err(e) = controller
                                .publish(BusMessage::ExecutionResult {
                                    result: result.clone(),
                                })
                                .await
                            {
                                error!(error = %e, "❌ Executor failed to publish ExecutionResult");
                            }
                        }
                    }
                }
            })
            .await;
    }

    // 🧠 LOGGER HANDLER
    controller
        .spawn_handler("logger", move |msg| async move {
            match &*msg {
                BusMessage::GoalSubmitted { goal_id, payload } => {
                    info!(%goal_id, ?payload, "🧠 [Logger] Goal submitted");
                }
                BusMessage::GoalUpdate { goal_id, payload } => {
                    info!(%goal_id, ?payload, "📊 [Logger] Goal updated");
                }
                BusMessage::ExecutionResult { result } => {
                    info!(?result, "✅ [Logger] Execution result");
                }
                BusMessage::CognitiveEvent { event } => {
                    info!(?event, "🧩 [Logger] Cognitive event");
                }
                BusMessage::Control { command, metadata } => {
                    warn!(?command, ?metadata, "⚙️ [Logger] Control command received");
                }
            }
        })
        .await;

    info!("✅ All default NeuralBus handlers registered successfully.");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::{BusConfig, BusMessage};
    use serde_json::json;
    use tokio::time::{sleep, Duration};

    #[tokio::test]
    async fn test_planner_executor_logger_flow() {
        // Initialize controller and handlers
        let controller = BusController::start(BusConfig::default())
            .await
            .expect("start controller");

        register_default_handlers(&controller).await;

        // Publish a sample goal
        controller
            .publish(BusMessage::GoalSubmitted {
                goal_id: "goal123".into(),
                payload: json!({"title": "Integrate Neural Reasoning"}),
            })
            .await
            .unwrap();

        // Give time for async handler tasks to process
        sleep(Duration::from_secs(1)).await;

        controller.shutdown().await;
    }
}
