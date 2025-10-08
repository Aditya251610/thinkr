//! neuralbus/src/main.rs
//!
//! Entry point for the Thinkr NeuralBus microservice.
//! This service acts as the communication backbone between cognitive agents.

use common::config::Settings;
use common::utils::logger::init_logger;
use neuralbus::{BusController, BusMessage, BusConfig};
use neuralbus::handler::register_default_handlers;
use serde_json::json;
use tracing::{info, warn};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // 🧩 Initialize logging
    init_logger();

    // ⚙️ Load configuration
    let settings = Settings::load().expect("Failed to load settings");
    info!("🧠 NeuralBus starting for app: {}", settings.app_name);

    // 🚀 Start bus controller
    let controller = BusController::start(BusConfig::default()).await?;

    // 🧩 Register handlers (Planner, Executor, Logger)
    register_default_handlers(&controller).await;

    // 🧠 Publish a sample goal
    controller
        .publish(BusMessage::GoalSubmitted {
            goal_id: "goal-demo-001".into(),
            payload: json!({
                "title": "Deploy Thinkr Core",
                "description": "Ensure all microservices are running",
                "priority": "High"
            }),
        })
        .await?;

    // 🌀 Simulate runtime activity
    for i in 1..=3 {
        controller
            .publish(BusMessage::CognitiveEvent {
                event: json!({ "iteration": i, "message": "thinking..." }),
            })
            .await?;
        tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    }

    warn!("🧩 Shutting down NeuralBus gracefully...");
    controller.shutdown().await;

    Ok(())
}
