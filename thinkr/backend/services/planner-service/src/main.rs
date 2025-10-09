use anyhow::Context;
use serde_json::json;
use std::time::Duration;
use tracing::{error, info};

use neuralbus::{BusConfig, BusController, BusMessage};
use common::config::Settings;
use common::utils::logger;

/// Simulated planning: break a goal into tasks.
fn decompose_goal_to_tasks(title: &str) -> Vec<String> {
    // Simple heuristic demo — replace with real planner later
    vec![
        format!("Analyze: {}", title),
        format!("Design: {}", title),
        format!("Implement: {}", title),
        format!("Verify: {}", title),
    ]
}

/// Register the planner handler(s) on the provided controller.
async fn register_planner_handlers(controller: &BusController) {
    // Planner: listens for GoalSubmitted and emits GoalUpdate events (one per task)
    controller
        .spawn_handler("planner", {
            let controller = controller.clone();
            move |msg| {
                let controller = controller.clone();
                async move {
                    match &*msg {
                        BusMessage::GoalSubmitted { goal_id, payload } => {
                            tracing::info!(goal_id = %goal_id, ?payload, "Planner: received goal");

                            // Determine a human-readable title if available
                            let title = payload
                                .get("title")
                                .and_then(|v| v.as_str())
                                .unwrap_or("untitled goal");

                            // Decompose goal into tasks
                            let tasks = decompose_goal_to_tasks(title);

                            for task in tasks.into_iter() {
                                // Build update payload
                                let update = json!({
                                    "goal_id": goal_id,
                                    "task": task,
                                    "status": "planned"
                                });

                                if let Err(e) = controller
                                    .publish(BusMessage::GoalUpdate {
                                        goal_id: goal_id.clone(),
                                        payload: update,
                                    })
                                    .await
                                {
                                    error!(error = %e, "Planner: failed to publish GoalUpdate");
                                }

                                // Optionally emit small cognitive event about planning progress
                                if let Err(e) = controller
                                    .publish(BusMessage::CognitiveEvent {
                                        event: json!({
                                            "service": "planner",
                                            "message": format!("Planned task for goal {}", goal_id),
                                        }),
                                    })
                                    .await
                                {
                                    error!(error = %e, "Planner: failed to publish CognitiveEvent");
                                }

                                // Simulate time taken to plan each task (remove or tune for production)
                                tokio::time::sleep(Duration::from_millis(50)).await;
                            }

                            tracing::info!(goal_id = %goal_id, "Planner: finished planning for goal");
                        }
                        _ => {
                            // ignore other messages
                        }
                    }
                }
            }
        })
        .await;
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // initialize logger from common (detects APP_ENV)
    logger::init_logger();

    // load application configuration
    let settings = Settings::load()
        .context("Failed to load settings (check config files or env vars)")?;
    info!(
        "🔧 Planner Service starting: app_name={} env={} port={}",
        settings.app_name, settings.environment, settings.port
    );

    // Start the shared bus controller
    let cfg = BusConfig {
        inbound_capacity: 1024,
        subscriber_capacity: 32,
        send_timeout_ms: 500,
    };
    let controller = BusController::start(cfg)
        .await
        .context("Failed to start BusController")?;

    // Register planner handlers
    register_planner_handlers(&controller).await;
    info!("✅ Planner handler registered");

    // Optional: publish a demonstration GoalSubmitted on startup (remove in real prod)
    let demo_goal_id = format!("goal-{}", uuid::Uuid::new_v4());
    let demo_payload = json!({
        "title": "Deploy Planner Demo",
        "description": "Demo goal created by planner-service on startup",
        "priority": "High"
    });

    controller
        .publish(BusMessage::GoalSubmitted {
            goal_id: demo_goal_id.clone(),
            payload: demo_payload,
        })
        .await
        .map_err(|e| anyhow::anyhow!("Failed to publish demo goal: {}", e))?;

    info!("📨 Published demo goal: {}", demo_goal_id);

    // Wait for Ctrl+C to shut down
    info!("🟢 Planner Service running — press Ctrl+C to stop.");
    tokio::signal::ctrl_c()
        .await
        .context("Failed to listen for shutdown signal")?;

    info!("🛑 Shutdown signal received — shutting down planner service...");
    controller.shutdown().await;

    info!("🧾 Planner Service shutdown complete.");
    Ok(())
}
