
mod http;
use neuralbus::{BusConfig, BusController, BusMessage};
use serde_json::json;
use std::sync::Arc;

#[tokio::main]
async fn main() {
    // Start bus controller so agent-service can publish/subscribe later
    let controller = BusController::start(BusConfig::default()).await.expect("Failed to start BusController");
    let controller_arc = Arc::new(controller);
    let controller_clone = controller_arc.clone();
    controller_clone.spawn_handler("agent-service", move |_msg| async move {
        // placeholder for agent-side bus logic (handle Control messages, etc.)
    }).await;
    let _ = controller_clone.publish(BusMessage::CognitiveEvent { event: json!({"service":"agent","message":"agent started"}) }).await;

    // For now, just start an HTTP server with /health endpoint
    let port = std::env::var("AGENT_SERVICE_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(4500);
    let app = http::build_http_routes(controller_arc);
    let addr = std::net::SocketAddr::from(([0, 0, 0, 0], port));
    println!("Agent Service HTTP listening on {}", addr);
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}
