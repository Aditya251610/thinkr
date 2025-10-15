use axum::{routing::{get, post}, Router, Json};
use serde::Deserialize;
use serde_json::json;
use neuralbus::{BusController, BusMessage};
use tracing::error;

#[derive(Deserialize)]
pub struct StartGoalRequest {
    pub title: String,
    pub description: Option<String>,
}

pub fn build_http_routes(controller: BusController) -> Router {
    let ctrl = controller.clone();
    Router::new()
        .route("/health", get(|| async { "🧠 Kernel Service healthy" }))
        .route("/start-goal", post({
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
}
