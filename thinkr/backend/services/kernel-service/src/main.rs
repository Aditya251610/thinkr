//! kernel-service/src/main.rs
//!
//! Thinkr Kernel Service — central orchestrator for all subsystems.
//!
//! Responsibilities:
//! - Initialize logging and configuration
//! - Start NeuralBus
//! - Register all default handlers (Planner, Executor, Logger)
//! - Spawn planner/executor background services
//! - Listen for shutdown signals and gracefully terminate

use std::time::Duration;
use std::net::SocketAddr;
use tokio::signal;
use tracing::{error, info, warn};
use chrono;
use common::{config::Settings, utils::logger::init_logger};
use neuralbus::{BusConfig, BusController};
use neuralbus::handler::register_default_handlers;
mod http;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // 1️⃣ Initialize logger
    init_logger();
    info!("🚀 Starting Thinkr Kernel Service...");

    // 2️⃣ Load configuration
    let settings = Settings::load().expect("Failed to load kernel settings");
    info!(
        "⚙️ Loaded configuration: app_name={}, env={}, port={}",
        settings.app_name, settings.environment, settings.port
    );

    // 3️⃣ Initialize the NeuralBus system with Redis transport
    let bus_cfg = BusConfig {
        inbound_capacity: 1024,
        subscriber_capacity: 64,
        send_timeout_ms: 300,
    };
    let redis_url = std::env::var("REDIS_URL").unwrap_or_else(|_| "redis://localhost:6379".to_string());
    info!("🔌 Connecting to Redis at: {}", redis_url);
    info!("📡 NeuralBus service name: kernel, channel: thinkr:bus:workflow");
    
    let controller = BusController::start_with_redis(
        bus_cfg,
        Some(redis_url.clone()),
        Some("kernel".to_string()),
        Some("thinkr:bus:workflow".to_string()),  // Use workflow channel
    ).await?;
    info!("✅ NeuralBus initialized successfully with Redis transport at {}", redis_url);

    // 4️⃣ Register default handlers (Planner, Executor, Logger)
    register_default_handlers(&controller).await;
    info!("✅ Default handlers registered");

    // 5️⃣ Spawn Axum HTTP server for /start-goal and /health endpoints
    let http_controller = controller.clone();
    let http_settings = settings.clone();
    let http_handle = tokio::spawn(async move {
        let app = http::build_http_routes(http_controller);
        let addr = SocketAddr::from(([0, 0, 0, 0], http_settings.port));
        info!("🧠 Kernel HTTP API listening on {}", addr);
        if let Err(e) = axum::serve(tokio::net::TcpListener::bind(addr).await.unwrap(), app).await {
            error!("Kernel HTTP server error: {}", e);
        }
    });

    // 6️⃣ Heartbeat Loop - TEMPORARILY DISABLED for testing
    info!("🧩 Thinkr Kernel running — press Ctrl+C to stop.");
    // let heartbeat_controller = controller.clone();
    // tokio::spawn(async move {
    //     loop {
    //         tokio::time::sleep(Duration::from_secs(15)).await;
    //         let evt = serde_json::json!({
    //             "message": "Kernel heartbeat",
    //             "service": "kernel",
    //             "timestamp": chrono::Utc::now().to_rfc3339()
    //         });
    //         let _ = heartbeat_controller.publish(neuralbus::BusMessage::CognitiveEvent { event: evt }).await;
    //     }
    // });

    // 7️⃣ Listen for shutdown signals (Ctrl+C, SIGTERM)
    signal::ctrl_c().await.expect("Failed to listen for Ctrl+C");

    warn!("🧩 Shutting down Thinkr Kernel gracefully...");
    controller.shutdown().await;

    // Wait for HTTP server to stop
    let _ = http_handle.await;
    info!("🧹 Kernel shutdown complete. Goodbye 👋");

    Ok(())
}

/// Simulated planner background task.
/// In future, this will start `planner-service` as its own crate.
async fn run_planner_service(controller: BusController) {
    info!("🧠 Planner service started");
    loop {
        tokio::time::sleep(Duration::from_secs(5)).await;
        if let Err(e) = controller
            .publish(neuralbus::BusMessage::CognitiveEvent {
                event: serde_json::json!({
                    "service": "planner",
                    "message": "Planning next phase..."
                }),
            })
            .await
        {
            error!(error = %e, "Failed to publish planner event");
        }
    }
}

/// Simulated executor background task.
async fn run_executor_service(controller: BusController) {
    info!("⚙️ Executor service started");
    loop {
        tokio::time::sleep(Duration::from_secs(8)).await;
        if let Err(e) = controller
            .publish(neuralbus::BusMessage::CognitiveEvent {
                event: serde_json::json!({
                    "service": "executor",
                    "message": "Executing task batch..."
                }),
            })
            .await
        {
            error!(error = %e, "Failed to publish executor event");
        }
    }
}

/// Simulated monitor background task.
async fn run_monitor_service(controller: BusController) {
    info!("📡 Monitor service started");
    loop {
        tokio::time::sleep(Duration::from_secs(10)).await;
        if let Err(e) = controller
            .publish(neuralbus::BusMessage::CognitiveEvent {
                event: serde_json::json!({
                    "service": "monitor",
                    "message": "System health check OK"
                }),
            })
            .await
        {
            error!(error = %e, "Failed to publish monitor event");
        }
    }
}
