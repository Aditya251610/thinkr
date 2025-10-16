
use std::env;
use anyhow::Context;
use neuralbus::{BusConfig, BusController, BusMessage};
use reqwest::Client;
use serde_json::Value;
use tracing::{error, info};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    common::utils::logger::init_logger();

    info!("🤖 Agent Service (Rust Proxy) starting");

    // Start NeuralBus controller with Redis transport
    let redis_url = env::var("REDIS_URL").unwrap_or_else(|_| "redis://localhost:6379".to_string());
    let controller = BusController::start_with_redis(
        BusConfig::default(),
        Some(redis_url),
        Some("agent-service".to_string()),
        Some("thinkr:bus:workflow".to_string()),
    )
    .await
    .context("Failed to start BusController")?;

    info!("✅ BusController started for Agent service with Redis transport");

    let client = Client::new();
    let controller_for_handler = controller.clone();

    controller
        .spawn_handler("agent-service", move |msg_arc| {
            let controller = controller_for_handler.clone();
            let client = client.clone();
            async move {
                let payload = match &*msg_arc {
                    BusMessage::ExecutionResult { result } => Some(result.clone()),
                    BusMessage::GoalUpdate { payload, .. } => Some(payload.clone()),
                    _ => None,
                };

                if let Some(payload) = payload {
                    info!("📨 Received event: {:?}", msg_arc.kind());
                    match send_to_python(&client, &payload).await {
                        Ok(ai_response) => {
                            let cognitive_event = BusMessage::CognitiveEvent { event: ai_response };
                            if let Err(e) = controller.publish(cognitive_event).await {
                                error!("Failed to publish CognitiveEvent: {:?}", e);
                            } else {
                                info!("📤 Published CognitiveEvent");
                            }
                        }
                        Err(e) => error!("Failed to get AI response: {:?}", e),
                    }
                }
            }
        })
        .await;

    // Keep the main task alive
    tokio::signal::ctrl_c().await?;
    info!("🛑 Agent Service shutting down");
    Ok(())
}

async fn send_to_python(client: &Client, payload: &Value) -> anyhow::Result<Value> {
    let python_url = env::var("PYTHON_AI_URL").unwrap_or_else(|_| "http://localhost:5050".to_string());
    let url = format!("{}/ai/analyze", python_url);
    let response = client.post(&url).json(payload).send().await?;
    let json: Value = response.json().await?;
    Ok(json)
}
