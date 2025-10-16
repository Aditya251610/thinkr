
use std::{time::Duration, net::SocketAddr};
use anyhow::Context;
use serde_json::json;
use tokio::time::sleep;
use tracing::{error, info};
use chrono;

use common::config::Settings;
use neuralbus::{BusConfig, BusController, BusMessage};
use neuralbus::redis_transport::RedisTransport;
use reqwest::Client;
mod http;
use dotenvy::dotenv;
use sqlx::{PgPool, postgres::PgPoolOptions};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    common::utils::logger::init_logger();

    let settings = Settings::load().context("Failed to load settings")?;
    info!(
        "🔧 Executor Service starting: app_name={} env={} port={}",
        settings.app_name, settings.environment, settings.port
    );

    // Start NeuralBus controller with Redis transport
    let redis_url = std::env::var("REDIS_URL").unwrap_or_else(|_| "redis://localhost:6379".to_string());
    let controller = BusController::start_with_redis(
        BusConfig {
            inbound_capacity: 1024,
            subscriber_capacity: 32,
            send_timeout_ms: 300,
        },
        Some(redis_url),
        Some("executor".to_string()),
        Some("thinkr:bus:workflow".to_string()),  // Use workflow channel
    )
    .await
    .context("Failed to start BusController")?;

    info!("✅ BusController started for Executor service with Redis transport");


    // Spawn Axum HTTP server
    let http_controller = controller.clone();
    let http_settings = settings.clone();
    // Connect to Postgres (optional)
    dotenv().ok();
    let database_url = std::env::var("DATABASE_URL").unwrap_or_default();
    let pool = if database_url.is_empty() {
        None
    } else {
        match PgPoolOptions::new()
            .max_connections(5)
            .acquire_timeout(std::time::Duration::from_secs(60))
            .connect(&database_url).await {
            Ok(p) => {
                // ensure executions table exists
                if let Err(e) = sqlx::query(
                    "CREATE TABLE IF NOT EXISTS executions (
                        id UUID PRIMARY KEY,
                        goal_id TEXT NOT NULL,
                        task JSONB NOT NULL,
                        status TEXT NOT NULL,
                        duration_ms INTEGER,
                        created_at TIMESTAMPTZ DEFAULT now()
                    )"
                ).execute(&p).await {
                    error!("Failed to create executions table: {}", e);
                }
                Some(p)
            }
            Err(e) => {
                error!("Failed to connect to Postgres: {}", e);
                None
            }
        }
    };

    let pool_state = pool.clone();
    tokio::spawn(async move {
        let router = http::build_http_routes(http_controller);
        let app = router.with_state(pool_state);
        let addr = SocketAddr::from(([0, 0, 0, 0], http_settings.port));
        info!("⚙️ Executor HTTP API listening on {}", addr);
        if let Err(e) = axum::serve(tokio::net::TcpListener::bind(addr).await.unwrap(), app).await {
            error!("Executor HTTP server error: {}", e);
        }
    });

    // ✅ Fix: clone the controller before moving it into the async closure
    let controller_for_handler = controller.clone();
    let http_client = Client::new();
    controller
        .spawn_handler("executor-service", move |msg_arc| {
            let controller = controller_for_handler.clone();
            let pool_for_handler = pool.clone();
            let client = http_client.clone();
            async move {
                match &*msg_arc {
                    BusMessage::GoalUpdate { goal_id, payload } => {
                        let task = payload.get("task").cloned().unwrap_or(json!("unknown"));
                        let task_str = task.as_str().unwrap_or("unknown");
                        info!(%goal_id, ?task, "⚙️ Executor received task for execution");

                        // Simulate task execution based on type
                        let (duration_ms, success) = match task_str {
                            t if t.contains("Analyze") => (500i32, true),
                            t if t.contains("Design") => (300i32, true),
                            t if t.contains("Implement") => (1000i32, true),
                            t if t.contains("Verify") => (200i32, true),
                            _ => (100i32, false), // unknown tasks fail
                        };

                        sleep(Duration::from_millis(duration_ms as u64)).await;

                        let status = if success { "completed" } else { "failed" };
                        let mut result = json!({
                            "id": uuid::Uuid::new_v4().to_string(),
                            "goal_id": goal_id,
                            "task": task,
                            "status": status,
                            "duration_ms": duration_ms
                        });
                        // persist execution result if DB present
                        if let Some(pool) = &pool_for_handler {
                            let id = uuid::Uuid::new_v4();
                            if let Err(e) = sqlx::query(
                                "INSERT INTO executions (id, goal_id, task, status, duration_ms) VALUES ($1::uuid, $2, $3, $4, $5)"
                            )
                            .bind(id.to_string())
                            .bind(goal_id)
                            .bind(serde_json::to_value(&task).unwrap())
                            .bind(status)
                            .bind(duration_ms)
                            .execute(pool).await {
                                error!("Failed to insert execution: {}", e);
                            }
                            // add the id to result
                            if let serde_json::Value::Object(ref mut map) = result {
                                map.insert("id".to_string(), serde_json::Value::String(id.to_string()));
                            }
                        }

                        if let Err(e) = controller.publish(BusMessage::ExecutionResult { result: result.clone() }).await {
                            error!(error = %e, "Failed to publish ExecutionResult");
                        } else {
                            info!(%goal_id, "✅ Published ExecutionResult for task");
                        }

                        // Best-effort forward ExecutionResult to memory HTTP ingest endpoint
                        let mem_url = std::env::var("SERVICE_MEMORY_URL").unwrap_or_else(|_| "http://127.0.0.1:4700".to_string());
                        let forward_url = format!("{}/events", mem_url);
                        let _ = client.post(&forward_url)
                            .header("Content-Type", "application/json")
                            .json(&serde_json::json!({"event_type":"ExecutionResult","payload": result.clone()}))
                            .send()
                            .await;

                        let evt = json!({
                            "service": "executor",
                            "message": format!("Executed task for goal {}", goal_id),
                            "task": task
                        });
                        if let Err(e) = controller.publish(BusMessage::CognitiveEvent { event: evt }).await {
                            error!(error = %e, "Failed to publish CognitiveEvent from executor");
                        }
                    }
                    _ => {}
                }
            }
        })
        .await;

    info!("✅ Executor handler registered");

    // If configured, start Redis subscriber to receive cross-process messages and re-inject
    if let Ok(redis_url) = std::env::var("REDIS_URL") {
        let channel = std::env::var("NEURALBUS_REDIS_CHANNEL").unwrap_or_else(|_| "thinkr:bus:global".to_string());
        let svc_name = std::env::var("SERVICE_NAME").unwrap_or_else(|_| "executor".to_string());
        let rt = RedisTransport::new(&redis_url, &channel, &svc_name).await;
        match rt {
            Ok(rt) => {
                let ctrl = controller.clone();
                tokio::spawn(async move {
                    let _ = rt.subscribe_loop(move |json| {
                        let ctrl = ctrl.clone();
                        tokio::spawn(async move {
                            // Expected envelope: { origin, timestamp, payload: { kind, payload } }
                            if let Some(payload) = json.get("payload") {
                                if let Some(kind) = payload.get("kind").and_then(|k| k.as_str()) {
                                    match kind {
                                        "GoalUpdate" => {
                                            if let Some(inner) = payload.get("payload") {
                                                if let Some(goal_id) = inner.get("goal_id").and_then(|g| g.as_str()) {
                                                    let update = inner.get("update").cloned().unwrap_or_else(|| serde_json::json!({}));
                                                    let _ = ctrl.publish(BusMessage::GoalUpdate { goal_id: goal_id.to_string(), payload: update }).await;
                                                }
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        })
                    }).await;
                });
            }
            Err(e) => error!(error = %e, "Failed to start RedisTransport subscriber"),
        }
    }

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

    // HEARTBEAT DISABLED TO PREVENT MESSAGE OVERLOAD
    // Heartbeat loop
    // let heartbeat_controller = controller.clone();
    // tokio::spawn(async move {
    //     loop {
    //         sleep(Duration::from_secs(60)).await; // Reduced frequency
    //         let evt = json!({
    //             "message": "Executor heartbeat",
    //             "service": "executor",
    //             "timestamp": chrono::Utc::now().to_rfc3339()
    //         });
    //         let _ = heartbeat_controller.publish(BusMessage::CognitiveEvent { event: evt }).await;
    //     }
    // });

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
