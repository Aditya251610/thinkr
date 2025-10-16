use axum::{Router, routing::post};
use tower_http::cors::CorsLayer;
use tracing::info;
use dotenvy::dotenv;
use chrono;

use neuralbus::{BusConfig, BusController, BusMessage};
use serde_json::json;

mod db;
mod utils;
mod models;
mod rate_limit;
mod routes;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenv().ok();
    tracing_subscriber::fmt().init();
    let pool = db::init_db(&std::env::var("DATABASE_URL")?).await?;
    // Start in-process BusController with Redis transport
    let redis_url = std::env::var("REDIS_URL").unwrap_or_else(|_| "redis://localhost:6379".to_string());
    let controller = BusController::start_with_redis(
        BusConfig::default(),
        Some(redis_url),
        Some("auth".to_string()),
        Some("thinkr:bus:workflow".to_string()),  // Use workflow channel
    ).await?;
    // spawn a minimal handler to receive Control messages (no-op)
    controller.spawn_handler("auth-service", move |_msg| async move {
        // Intentionally minimal - placeholder for future logic
    }).await;
    // Publish startup CognitiveEvent
    let _ = controller.publish(BusMessage::CognitiveEvent { event: json!({"service":"auth","message":"auth started"}) }).await;
    info!("🔐 Auth Service starting on port 4000 with Redis transport...");

    // Heartbeat loop
    let heartbeat_controller = controller.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(15)).await;
            let evt = json!({
                "message": "Auth heartbeat",
                "service": "auth",
                "timestamp": chrono::Utc::now().to_rfc3339()
            });
            let _ = heartbeat_controller.publish(BusMessage::CognitiveEvent { event: evt }).await;
        }
    });

    let app = Router::new()
        .route("/auth/generate", post(routes::generate::generate_key))
        .route("/auth/validate", post(routes::validate::validate_key))
        .route("/auth/revoke", post(routes::revoke::revoke_key))
        .route("/auth/list", post(routes::list::list_keys))
        .route("/auth/rotate", post(routes::rotate::rotate_key))
        .route("/auth/usage", post(routes::usage::get_usage))
        .layer(CorsLayer::permissive())
        .with_state(pool);

    axum::serve(
        tokio::net::TcpListener::bind("0.0.0.0:4000").await?,
        app.into_make_service(),
    )
    .await?;

    Ok(())
}
