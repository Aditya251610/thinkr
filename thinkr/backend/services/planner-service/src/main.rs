use anyhow::Context;
use serde_json::json;
use std::{time::Duration, net::SocketAddr};
use tracing::{error, info};
use chrono;
// use axum::server::Server; // Not needed with axum::serve pattern

use neuralbus::{BusConfig, BusController, BusMessage};
use neuralbus::redis_transport::RedisTransport;
use common::config::Settings;
use common::utils::init_logger;
mod http;

use dotenvy::dotenv;
use sqlx::{PgPool, postgres::PgPoolOptions};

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
async fn register_planner_handlers(controller: &BusController, pool: Option<PgPool>) {
    // Planner: listens for GoalSubmitted and emits GoalUpdate events (one per task)
    controller
        .spawn_handler("planner", {
            let controller = controller.clone();
            let pool = pool.clone();
            move |msg| {
                let controller = controller.clone();
                let pool = pool.clone();
                async move {
                    match &*msg {
                        BusMessage::GoalSubmitted { goal_id, payload } => {
                            tracing::info!(goal_id = %goal_id, ?payload, "Planner: received goal");

                            // Persist goal if DB available
                            if let Some(pool) = &pool {
                                let title = payload.get("title").and_then(|v| v.as_str()).unwrap_or("untitled");
                                let description = payload.get("description").and_then(|v| v.as_str());
                                if let Err(e) = sqlx::query(
                                    "INSERT INTO goals (id, title, description) VALUES ($1, $2, $3)"
                                )
                                .bind(goal_id)
                                .bind(title)
                                .bind(description)
                                .execute(pool).await {
                                    tracing::error!(error=%e, "Failed to persist goal");
                                }
                            }

                            // Determine a human-readable title if available
                            let title = payload
                                .get("title")
                                .and_then(|v| v.as_str())
                                .unwrap_or("untitled goal");

                            // Decompose goal into tasks
                            let tasks = decompose_goal_to_tasks(title);

                            for task in tasks.into_iter() {
                                // Persist task if DB available
                                let task_id = if let Some(pool) = &pool {
                                    let id = uuid::Uuid::new_v4();
                                    if let Err(e) = sqlx::query(
                                        "INSERT INTO tasks (id, goal_id, task, status) VALUES ($1, $2, $3, $4)"
                                    )
                                    .bind(id)
                                    .bind(goal_id)
                                    .bind(&task)
                                    .bind("planned")
                                    .execute(pool).await {
                                        tracing::error!(error=%e, "Failed to persist task");
                                    }
                                    Some(id.to_string())
                                } else {
                                    None
                                };

                                // Build update payload
                                let mut update = json!({
                                    "goal_id": goal_id,
                                    "task": task,
                                    "status": "planned"
                                });
                                if let Some(id) = task_id {
                                    update["task_id"] = json!(id);
                                }

                                // clone the update because we may publish it locally and also
                                // send it over Redis (both consume the value)
                                if let Err(e) = controller
                                    .publish(BusMessage::GoalUpdate {
                                        goal_id: goal_id.clone(),
                                        payload: update.clone(),
                                    })
                                    .await
                                {
                                    error!(error = %e, "Planner: failed to publish GoalUpdate");
                                }

                                // If configured, also publish via Redis for cross-process delivery
                                if let Ok(redis_url) = std::env::var("REDIS_URL") {
                                    let channel = std::env::var("NEURALBUS_REDIS_CHANNEL").unwrap_or_else(|_| "thinkr:bus:global".to_string());
                                        if let Ok(redis) = RedisTransport::new(&redis_url, &channel, &std::env::var("SERVICE_NAME").unwrap_or_else(|_| "planner".to_string())).await {
                                            // publish envelope with kind and payload; clone values to avoid moves
                                            let env = serde_json::json!({"kind":"GoalUpdate","payload": {"goal_id": goal_id.clone(), "update": update.clone()}});
                                            let _ = redis.publish(&env).await;
                                        }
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
                        _ => {}
                    }
                }
            }
        });

}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Load settings and initialize logger
    let settings = Settings::load().context("Failed to load settings")?;
    init_logger();

    // Set up NeuralBus
    let bus_config = BusConfig::default();
    let controller = BusController::start(bus_config).await?;

    // Connect to Postgres for persistence (optional)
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
                // ensure tables
                if let Err(e) = sqlx::query(r#"
                    CREATE TABLE IF NOT EXISTS goals (
                        id TEXT PRIMARY KEY,
                        title TEXT NOT NULL,
                        description TEXT,
                        created_at TIMESTAMPTZ DEFAULT now()
                    )
                "#).execute(&p).await {
                    tracing::error!(error=%e, "Failed to ensure goals table");
                }

                if let Err(e) = sqlx::query(r#"
                    CREATE TABLE IF NOT EXISTS tasks (
                        id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
                        goal_id TEXT NOT NULL,
                        task TEXT NOT NULL,
                        status TEXT NOT NULL,
                        created_at TIMESTAMPTZ DEFAULT now()
                    )
                "#).execute(&p).await {
                    tracing::error!(error=%e, "Failed to ensure tasks table");
                }

                Some(p)
            }
            Err(e) => {
                tracing::error!(error=%e, "Failed to connect to Postgres for planner");
                None
            }
        }
    };

    // Register planner handlers
    register_planner_handlers(&controller, pool.clone()).await;

    // Heartbeat loop
    let heartbeat_controller = controller.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(15)).await;
            let evt = json!({
                "message": "Planner heartbeat",
                "service": "planner",
                "timestamp": chrono::Utc::now().to_rfc3339()
            });
            let _ = heartbeat_controller.publish(BusMessage::CognitiveEvent { event: evt }).await;
        }
    });

    // Build Axum HTTP server
    let router = http::build_http_routes(controller.clone());
    let app = router.with_state(pool.clone());
    let port = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(4300);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    info!(%addr, "Starting Planner Service HTTP server");

    if let Err(e) = axum::serve(tokio::net::TcpListener::bind(addr).await.unwrap(), app).await {
        tracing::error!(error = %e, "Planner HTTP server error");
    }

    Ok(())
}
