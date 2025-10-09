use std::sync::Arc;

use anyhow::Result;
use serde_json::json;
use tokio::time::{sleep, Duration};
use tracing::{info, warn};

use common::config::Settings;
use common::utils::logger;
use neuralbus::{BusConfig, BusController, BusMessage};

#[tokio::main]
async fn main() -> Result<()> {
    // init logger early
    logger::init_logger();

    // load settings (from common::config::Settings)
    let settings = Settings::load().expect("Failed to load settings");
    info!(
        "🔎 Reasoner Service starting: app_name={} env={} port={}",
        settings.app_name, settings.environment, settings.port
    );

    // Start bus controller (NeuralBus)
    let cfg = BusConfig {
        inbound_capacity: 1024,
        subscriber_capacity: 256,
        send_timeout_ms: 500,
    };
    let controller = BusController::start(cfg).await?;
    info!("✅ BusController started for Reasoner service");

    // Register the reasoner handler
    // We'll analyze ExecutionResult events and take action:
    // - If status != "completed", create a follow-up GoalSubmitted to retry / investigate.
    // - If status == "completed" but duration_ms is high, emit a CognitiveEvent for monitoring.
    {
        // clone controller for closure capture (avoid move/borrow issues)
        let ctrl_for_handler = controller.clone();
        ctrl_for_handler
            .spawn_handler("reasoner", move |msg_arc| {
                let ctrl = ctrl_for_handler.clone();
                async move {
                    match &*msg_arc {
                        BusMessage::ExecutionResult { result } => {
                            // example shape: { "goal_id": "...", "task": "...", "status": "completed", "duration_ms": 250 }
                            let status = result
                                .get("status")
                                .and_then(|v| v.as_str())
                                .unwrap_or_default()
                                .to_lowercase();

                            let goal_id = result
                                .get("goal_id")
                                .and_then(|v| v.as_str())
                                .unwrap_or("unknown")
                                .to_string();

                            if status != "completed" {
                                // failed or partial: submit a retry goal with context
                                let retry_payload = json!({
                                    "title": format!("Retry: {}", result.get("task").and_then(|t| t.as_str()).unwrap_or("task")),
                                    "description": format!("Reasoner detected failure for goal {} (status={}). Scheduling retry.", goal_id, status),
                                    "source": "reasoner",
                                    "origin_goal": goal_id,
                                    "priority": "High",
                                });

                                if let Err(e) = ctrl.publish(BusMessage::GoalSubmitted {
                                    goal_id: format!("reasoner-retry-{}", uuid::Uuid::new_v4()),
                                    payload: retry_payload,
                                }).await {
                                    warn!(error = %e, "reasoner failed to publish retry goal");
                                } else {
                                    info!(origin = %goal_id, "Reasoner scheduled retry goal");
                                }
                            } else {
                                // success: optionally check perf signals
                                if let Some(duration) = result.get("duration_ms").and_then(|d| d.as_i64()) {
                                    if duration > 1000 {
                                        // high duration — notify monitor / logging via CognitiveEvent
                                        let evt = json!({
                                            "message": "Execution slow",
                                            "goal_id": goal_id,
                                            "duration_ms": duration,
                                            "service": "reasoner"
                                        });
                                        let _ = ctrl.publish(BusMessage::CognitiveEvent { event: evt }).await;
                                    }
                                }
                            }
                        }
                        _ => {
                            // ignore other messages
                        }
                    }
                }
            })
            .await;
    }

    info!("✅ Reasoner handler registered");

    // Publish a small startup event (optional)
    let startup_evt = json!({
        "message": "Reasoner service online",
        "app": settings.app_name,
    });
    let _ = controller
        .publish(BusMessage::CognitiveEvent { event: startup_evt })
        .await;

    info!("🟢 Reasoner Service running — press Ctrl+C to stop.");

    // Keep running until Ctrl+C, periodically emit heartbeat events.
    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                info!("🛑 Ctrl+C received — shutting down Reasoner Service");
                break;
            }
            _ = sleep(Duration::from_secs(10)) => {
                // heartbeat
                let hb = json!({
                    "message": "Reasoner heartbeat",
                    "ts": chrono::Utc::now().to_rfc3339(),
                    "service": "reasoner"
                });
                let _ = controller.publish(BusMessage::CognitiveEvent { event: hb }).await;
            }
        }
    }

    // shutdown bus gracefully
    controller.shutdown().await;

    info!("✔ Reasoner Service stopped cleanly");
    Ok(())
}
