use axum::{Router, routing::{get, post}, Json, extract::State};
use serde::{Deserialize, Serialize};
use tower_http::cors::CorsLayer;
use neuralbus::{BusController, BusMessage};
use serde_json::json;
use std::sync::Arc;

#[derive(Deserialize)]
pub struct SubmitGoalRequest {
    pub title: String,
    pub description: Option<String>,
}

#[derive(Serialize)]
pub struct SubmitGoalResponse {
    pub goal_id: String,
    pub status: String,
}

pub fn build_http_routes(controller: Arc<BusController>) -> Router {
    Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/submit-goal", post(submit_goal))
        .layer(CorsLayer::permissive())
        .with_state(controller)
}

async fn submit_goal(
    State(controller): State<Arc<BusController>>,
    Json(req): Json<SubmitGoalRequest>,
) -> Json<SubmitGoalResponse> {
    let goal_id = uuid::Uuid::new_v4().to_string();
    let payload = json!({
        "title": req.title,
        "description": req.description,
        "goal_id": goal_id.clone()
    });

    if let Err(e) = controller.publish(BusMessage::GoalSubmitted {
        goal_id: goal_id.clone(),
        payload,
    }).await {
        tracing::error!("Failed to publish GoalSubmitted: {}", e);
        return Json(SubmitGoalResponse {
            goal_id,
            status: "error".to_string(),
        });
    }

    Json(SubmitGoalResponse {
        goal_id,
        status: "submitted".to_string(),
    })
}
