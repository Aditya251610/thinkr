use axum::{routing::{get, post}, Router, Json, extract::State, Extension};
use serde::Deserialize;
use serde_json::json;
use neuralbus::{BusController, BusMessage};
use tracing::error;
use sqlx::PgPool;

#[derive(Deserialize)]
pub struct ExecuteRequest {
    pub goal_id: String,
    pub task: String,
}

async fn health() -> &'static str {
    "⚙️ Executor Service healthy"
}

async fn execute_handler(
    Extension(controller): Extension<BusController>,
    State(pool): State<Option<PgPool>>,
    Json(payload): Json<ExecuteRequest>,
) -> Json<serde_json::Value> {
    // persist execution request as 'accepted'
    if let Some(pool) = &pool {
        let id = uuid::Uuid::new_v4();
        if let Err(e) = sqlx::query(
            "INSERT INTO executions (id, goal_id, task, status, duration_ms) VALUES ($1::uuid, $2, $3, $4, $5)",
        )
        .bind(id.to_string())
        .bind(&payload.goal_id)
        .bind(serde_json::to_value(&payload.task).unwrap())
        .bind("accepted")
        .bind(0i32)
        .execute(pool)
        .await
        {
            error!("Failed to insert execution request: {}", e);
        }
    }

    let result = json!({
        "goal_id": payload.goal_id,
        "task": payload.task,
        "status": "started",
        "timestamp": chrono::Utc::now().to_rfc3339(),
    });

    if let Err(e) = controller.publish(BusMessage::GoalUpdate {
        goal_id: payload.goal_id.clone(),
        payload: result.clone(),
    }).await {
        error!(error = %e, "Failed to publish GoalUpdate from /execute");
        return Json(json!({ "error": e.to_string() }));
    }

    Json(json!({ "status": "accepted", "task": payload.task }))
}

pub fn build_http_routes(controller: BusController) -> Router<Option<PgPool>> {
    Router::new()
        .route("/health", get(health))
        .route("/execute", post(execute_handler))
        .layer(Extension(controller))
}