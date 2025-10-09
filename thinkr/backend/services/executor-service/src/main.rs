use std::time::Duration;

use anyhow::Context;
use serde_json::json;
use tokio::time::sleep;
use tracing::{error, info};

use common::config::Settings;
use neuralbus::{BusConfig, BusController, BusMessage};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    common::utils::logger::init_logger();

    let settings = Settings::load().context("Failed to load settings")?;
    info!(
        "🔧 Executor Service starting: app_name={} env={} port={}",
        settings.app_name, settings.environment, settings.port
    );

    // Start NeuralBus controller
    let controller = BusController::start(BusConfig {
        inbound_capacity: 1024,
        subscriber_capacity: 32,
        send_timeout_ms: 300,
    })
    .await
    .context("Failed to start BusController")?;

    info!("✅ BusController started for Executor service");

    // ✅ Fix: clone the controller before moving it into the async closure
    let controller_for_handler = controller.clone();

    controller
        .spawn_handler("executor-service", move |msg_arc| {
            let controller = controller_for_handler.clone();
            async move {
                match &*msg_arc {
                    BusMessage::GoalUpdate { goal_id, payload } => {
                        let task = payload.get("task").cloned().unwrap_or(json!("unknown"));
                        info!(%goal_id, ?task, "⚙️ Executor received task for execution");

                        sleep(Duration::from_millis(200)).await;

                        let result = json!({
                            "id": uuid::Uuid::new_v4().to_string(),
                            "goal_id": goal_id,
                            "task": task,
                            "status": "completed",
                            "duration_ms": 200
                        });

                        if let Err(e) =
                            controller.publish(BusMessage::ExecutionResult { result: result.clone() }).await
                        {
                            error!(error = %e, "Failed to publish ExecutionResult");
                        } else {
                            info!(%goal_id, "✅ Published ExecutionResult for task");
                        }

                        let evt = json!({
                            "service": "executor",
                            "message": format!("Executed task for goal {}", goal_id),
                            "task": task
                        });
                        if let Err(e) =
                            controller.publish(BusMessage::CognitiveEvent { event: evt }).await
                        {
                            error!(error = %e, "Failed to publish CognitiveEvent from executor");
                        }
                    }
                    _ => {}
                }
            }
        })
        .await;

    info!("✅ Executor handler registered");

    // Publish a startup event (uses the original controller)
    let startup_evt = json!({
        "service": "executor",
        "message": "executor started",
    });
    if let Err(e) = controller
        .publish(BusMessage::CognitiveEvent { event: startup_evt })
        .await
    {
        error!(error = %e, "Failed to publish startup CognitiveEvent");
    }

    tokio::select! {
        _ = tokio::signal::ctrl_c() => {
            info!("🛑 Executor Service received shutdown signal");
        }
    }

    info!("🧠 Executor Service shutting down...");
    controller.shutdown().await;
    info!("✅ Executor Service exited");

    Ok(())
}
