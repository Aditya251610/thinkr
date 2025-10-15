use axum::{Router, routing::{get, post}, Json, extract::State};
use serde::Deserialize;
use serde_json::json;
use neuralbus::{BusController, BusMessage};
use tracing::error;
use reqwest::Client;

#[derive(Deserialize)]
pub struct StartGoalRequest {
    pub title: String,
    pub description: Option<String>,
}

pub fn build_http_routes(controller: BusController) -> Router {
    let ctrl = controller.clone();
    let client = Client::new();
    Router::new()
        .route("/health", get(|| async { "🧠 Kernel Service healthy" }))
        .route("/start-goal", post({
            let ctrl = ctrl.clone();
            move |Json(req): Json<StartGoalRequest>| {
                let ctrl = ctrl.clone();
                async move {
                    let goal_id = uuid::Uuid::new_v4().to_string();
                    let payload = json!({
                        "title": req.title,
                        "description": req.description,
                        "goal_id": goal_id.clone()
                    });

                    if let Err(e) = ctrl.publish(BusMessage::GoalSubmitted {
                        goal_id: goal_id.clone(),
                        payload,
                    }).await {
                        error!(error = %e, "Failed to publish GoalSubmitted from /start-goal");
                        return Json(json!({ "error": e.to_string() }));
                    }

                    Json(json!({ "status": "goal submitted", "goal_id": goal_id }))
                }
            }
        }))
        .route("/status", get({
            let client = client.clone();
            move || async move {
                // Query Monitor service for overall health
                match client.get("http://localhost:4100/health").send().await {
                    Ok(resp) if resp.status().is_success() => {
                        match resp.json::<serde_json::Value>().await {
                            Ok(data) => Json(data),
                            Err(e) => Json(json!({ "error": format!("Failed to parse monitor response: {}", e) })),
                        }
                    }
                    Ok(resp) => Json(json!({ "error": format!("Monitor service error: {}", resp.status()) })),
                    Err(e) => Json(json!({ "error": format!("Failed to contact monitor: {}", e) })),
                }
            }
        }))
        .layer(tower_http::cors::CorsLayer::permissive())
}
