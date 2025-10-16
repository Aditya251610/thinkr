use anyhow::Result;
use chrono::{DateTime, Utc};
use parking_lot::Mutex;
use serde_json::json;
use std::{collections::HashMap, sync::Arc, time::Duration};
use tokio::time::sleep;
use tracing::{error, info, warn};

use common::{config::Settings, utils::logger};
use neuralbus::{BusConfig, BusController, BusMessage};
mod http;

/// Time window before considering a service as offline.
const HEARTBEAT_TIMEOUT_SECS: i64 = 60;

/// How often to check service health.
const MONITOR_INTERVAL_SECS: u64 = 15;

/// Global service state (shared between threads).
type ServiceMap = Arc<Mutex<HashMap<String, DateTime<Utc>>>>;

#[tokio::main]
async fn main() -> Result<()> {
    // --- Step 1: Initialize logger and settings ---
    logger::init_logger();
    let settings = Settings::load()?;
    info!(
        "🩺 Monitor Service starting: app_name={} env={} port={}",
        settings.app_name, settings.environment, settings.port
    );

    // --- Step 2: Start NeuralBus controller with Redis transport ---
    let redis_url = std::env::var("REDIS_URL").unwrap_or_else(|_| "redis://localhost:6379".to_string());
    let controller = BusController::start_with_redis(
        BusConfig {
            inbound_capacity: 1024,
            subscriber_capacity: 256,
            send_timeout_ms: 500,
        },
        Some(redis_url),
        Some("monitor".to_string()),
        Some("thinkr:bus:workflow".to_string()),  // Use workflow channel  
    )
    .await?;
    info!("✅ BusController started for Monitor Service with Redis transport");

    // Shared state for service heartbeats
    let service_state: ServiceMap = Arc::new(Mutex::new(HashMap::new()));

    // --- Step 1.5: Start Axum HTTP server ---
    let http_port = settings.port;
    let service_state_for_http = service_state.clone();
    tokio::spawn(async move {
        let app = http::build_http_routes(service_state_for_http);
        let addr = std::net::SocketAddr::from(([0, 0, 0, 0], http_port));
        axum::serve(
            tokio::net::TcpListener::bind(addr).await.unwrap(),
            app,
        )
        .await
        .unwrap();
    });

    // --- Step 3: Subscribe to Cognitive Events ---
    {
        let controller = controller.clone();
        let service_state = service_state.clone();

        controller
            .spawn_handler("monitor-service", move |msg_arc| {
                let service_state = service_state.clone();
                async move {
                    if let BusMessage::CognitiveEvent { event } = &*msg_arc {
                        if let Some(service_name) = event.get("service").and_then(|v| v.as_str()) {
                            let now = Utc::now();
                            let mut map = service_state.lock();
                            map.insert(service_name.to_string(), now);
                            info!(
                                "❤️ Received heartbeat/event from: {} at {}",
                                service_name, now
                            );
                        }
                    }
                }
            })
            .await;
    }

    info!("🧠 Monitor handler registered");

    // --- Step 4: Start periodic health check loop ---
    let controller_clone = controller.clone();
    let state_clone = service_state.clone();

    tokio::spawn(async move {
        loop {
            sleep(Duration::from_secs(MONITOR_INTERVAL_SECS)).await;

            let now = Utc::now();
            // Collect offline services and their last_seen timestamps first
            let offline_services: Vec<(String, DateTime<Utc>)> = {
                let map = state_clone.lock();
                map.iter()
                    .filter_map(|(service, last_seen)| {
                        let diff = now.signed_duration_since(*last_seen).num_seconds();
                        if diff > HEARTBEAT_TIMEOUT_SECS {
                            Some((service.clone(), *last_seen))
                        } else {
                            None
                        }
                    })
                    .collect()
            };

            // Now publish alerts outside the lock scope
            for (service, last_seen) in offline_services {
                warn!(
                    "⚠️ Service '{}' considered OFFLINE — last seen {} seconds ago.",
                    service,
                    now.signed_duration_since(last_seen).num_seconds()
                );

                let alert = json!({
                    "message": "Service heartbeat missing",
                    "service": service,
                    "last_seen": last_seen.to_rfc3339(),
                    "timestamp": now.to_rfc3339(),
                    "status": "offline"
                });

                if let Err(e) = controller_clone
                    .publish(BusMessage::Control {
                        command: "ServiceDown".to_string(),
                        metadata: Some(alert),
                    })
                    .await
                {
                    error!(error = %e, "Failed to publish service offline alert");
                }
            }
        }
    });

    // Heartbeat loop
    let heartbeat_controller = controller.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(15)).await;
            let evt = json!({
                "message": "Monitor heartbeat",
                "service": "monitor",
                "timestamp": Utc::now().to_rfc3339()
            });
            let _ = heartbeat_controller.publish(BusMessage::CognitiveEvent { event: evt }).await;
        }
    });

    info!("🟢 Monitor Service is running — watching all services...");

    // --- Step 5: Graceful shutdown ---
    tokio::signal::ctrl_c().await?;
    controller.shutdown().await;
    info!("🛑 Monitor Service stopped cleanly");
    Ok(())
}
