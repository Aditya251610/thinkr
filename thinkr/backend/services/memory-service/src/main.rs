use anyhow::Result;
use serde_json::json;
use std::{fs, path::PathBuf, sync::Arc};
use tokio::{
    fs::OpenOptions,
    io::AsyncWriteExt,
    time::{sleep, Duration},
};
use tracing::{error, info};

use common::config::Settings;
use common::utils::logger;
use neuralbus::{BusConfig, BusController, BusMessage};

#[tokio::main]
async fn main() -> Result<()> {
    // --- Step 1: Initialize logging ---
    logger::init_logger();
    let settings = Settings::load()?;
    info!(
        "🧠 Memory Service starting: app_name={} env={} port={}",
        settings.app_name, settings.environment, settings.port
    );

    // --- Step 2: Setup local data directory ---
    let data_dir = PathBuf::from("data/memory");
    if !data_dir.exists() {
        fs::create_dir_all(&data_dir)?;
        info!("📁 Created memory data directory: {:?}", data_dir);
    }

    let file_path = data_dir.join("events.json");
    if !file_path.exists() {
        fs::write(&file_path, "[]")?;
        info!("📝 Initialized empty memory log file");
    }

    // --- Step 3: Start Bus Controller ---
    let bus = BusController::start(BusConfig {
        inbound_capacity: 1024,
        subscriber_capacity: 256,
        send_timeout_ms: 500,
    })
    .await?;
    info!("✅ BusController started for Memory Service");

    // --- Step 4: Register message handlers ---
    {
        let file_path = file_path.clone();
        let controller = bus.clone();
        controller
            .spawn_handler("memory-service", move |msg_arc| {
                let file_path = file_path.clone();
                async move {
                    // Deserialize message type + payload for storage
                    let serialized = match &*msg_arc {
                        BusMessage::GoalSubmitted { goal_id, payload } => {
                            json!({
                                "timestamp": chrono::Utc::now().to_rfc3339(),
                                "type": "GoalSubmitted",
                                "goal_id": goal_id,
                                "payload": payload
                            })
                        }
                        BusMessage::GoalUpdate { goal_id, payload } => {
                            json!({
                                "timestamp": chrono::Utc::now().to_rfc3339(),
                                "type": "GoalUpdate",
                                "goal_id": goal_id,
                                "payload": payload
                            })
                        }
                        BusMessage::ExecutionResult { result } => {
                            json!({
                                "timestamp": chrono::Utc::now().to_rfc3339(),
                                "type": "ExecutionResult",
                                "result": result
                            })
                        }
                        BusMessage::CognitiveEvent { event } => {
                            json!({
                                "timestamp": chrono::Utc::now().to_rfc3339(),
                                "type": "CognitiveEvent",
                                "event": event
                            })
                        }
                        BusMessage::Control { command, metadata } => {
                            json!({
                                "timestamp": chrono::Utc::now().to_rfc3339(),
                                "type": "Control",
                                "command": command,
                                "metadata": metadata
                            })
                        }
                    };

                    // Append to file
                    if let Err(e) = append_json_line(&file_path, &serialized).await {
                        error!(error = %e, "Failed to append message to memory file");
                    }
                }
            })
            .await;
    }

    info!("✅ Memory handler registered");

    // --- Step 5: Publish startup event ---
    let startup_evt = json!({
        "message": "Memory service online",
        "service": "memory",
    });
    bus.publish(BusMessage::CognitiveEvent { event: startup_evt })
        .await?;

    info!("🟢 Memory Service running — press Ctrl+C to stop.");

    // --- Step 6: Heartbeat Loop ---
    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                info!("🛑 Ctrl+C received — shutting down Memory Service");
                break;
            }
            _ = sleep(Duration::from_secs(15)) => {
                let evt = json!({
                    "message": "Memory heartbeat",
                    "service": "memory",
                    "timestamp": chrono::Utc::now().to_rfc3339()
                });
                let _ = bus.publish(BusMessage::CognitiveEvent { event: evt }).await;
            }
        }
    }

    // --- Step 7: Shutdown ---
    bus.shutdown().await;
    info!("✔ Memory Service stopped cleanly");
    Ok(())
}

/// Append a single JSON entry to a JSON array file.
/// This reads, appends, and overwrites the file.
async fn append_json_line(path: &PathBuf, entry: &serde_json::Value) -> Result<()> {
    // Read file contents
    let content = fs::read_to_string(&path)?;
    let mut arr: Vec<serde_json::Value> = serde_json::from_str(&content).unwrap_or_default();

    // Append new entry
    arr.push(entry.clone());

    // Rewrite
    let mut file = OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(&path)
        .await?;

    let updated = serde_json::to_string_pretty(&arr)?;
    file.write_all(updated.as_bytes()).await?;
    file.flush().await?;

    Ok(())
}
