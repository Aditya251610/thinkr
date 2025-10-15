
use axum::{routing::{get, post}, Router, Json, extract::State, Extension};
use serde::Deserialize;
use serde_json::json;
use neuralbus::{BusController, BusMessage};
use neuralbus::redis_transport::RedisTransport;
use tracing::error;
use sqlx::PgPool;
use reqwest::Client;

#[derive(Deserialize)]
pub struct PlanRequest {
    pub goal_id: String,
    pub title: String,
    pub description: String,
}

async fn plan_handler(
    Extension(controller): Extension<BusController>,
    State(pool): State<Option<PgPool>>,
    Json(req): Json<PlanRequest>,
) -> Json<serde_json::Value> {
    let payload = json!({
        "title": req.title,
        "description": req.description,
    });

    if let Some(pool) = &pool {
        if let Err(e) = sqlx::query(
            "INSERT INTO goals (id, title, description) VALUES ($1, $2, $3) ON CONFLICT (id) DO NOTHING",
        )
        .bind(&req.goal_id)
        .bind(&req.title)
        .bind(&req.description)
        .execute(pool)
        .await {
            error!(error=%e, "Failed to insert goal into DB");
        }
    }

    if let Err(e) = controller.publish(BusMessage::GoalSubmitted { goal_id: req.goal_id.clone(), payload: payload.clone() }).await {
        error!(error=%e, "Failed to publish GoalSubmitted from /plan");
        return Json(json!({ "error": e.to_string() }));
    }

    let tasks = super::decompose_goal_to_tasks(&req.title);
    // create a reqwest client for forwarding
    let client = Client::new();
    for task in tasks.iter() {
        let update = json!({ "goal_id": req.goal_id, "task": task, "status": "planned" });

        if let Some(pool) = &pool {
            if let Err(e) = sqlx::query(
                "INSERT INTO tasks (goal_id, task, status) VALUES ($1, $2, $3)",
            )
            .bind(&req.goal_id)
            .bind(task)
            .bind("planned")
            .execute(pool)
            .await {
                error!(error=%e, "Failed to insert task into DB");
            }
        }

        if let Err(e) = controller.publish(BusMessage::GoalUpdate { goal_id: req.goal_id.clone(), payload: update.clone() }).await {
            error!(error=%e, "Failed to publish GoalUpdate");
        }

        // Also publish to Redis for cross-process delivery when configured
        if let Ok(redis_url) = std::env::var("REDIS_URL") {
            let channel = std::env::var("NEURALBUS_REDIS_CHANNEL").unwrap_or_else(|_| "thinkr:bus:global".to_string());
            if let Ok(redis) = RedisTransport::new(&redis_url, &channel, &std::env::var("SERVICE_NAME").unwrap_or_else(|_| "planner".to_string())).await {
                let env = serde_json::json!({"kind":"GoalUpdate","payload": {"goal_id": req.goal_id.clone(), "update": update.clone()}});
                let _ = redis.publish(&env).await;
            }
        }

        // Best-effort forward to memory service HTTP ingest endpoint
        let mem_url = std::env::var("SERVICE_MEMORY_URL").unwrap_or_else(|_| "http://127.0.0.1:4700".to_string());
        let forward_url = format!("{}/events", mem_url);
        let _ = client
            .post(&forward_url)
            .header("Content-Type", "application/json")
            .json(&serde_json::json!({"event_type":"GoalUpdate","payload": update.clone()}))
            .send()
            .await;

        // Best-effort forward to executor's HTTP execute endpoint so the executor can run the task
        let exec_url = std::env::var("SERVICE_EXECUTOR_URL").unwrap_or_else(|_| "http://127.0.0.1:4200".to_string());
        let exec_forward = format!("{}/execute", exec_url);
        let exec_body = serde_json::json!({"goal_id": req.goal_id, "task": task});
        let _ = client
            .post(&exec_forward)
            .header("Content-Type", "application/json")
            .json(&exec_body)
            .send()
            .await;
    }

    Json(json!({ "status": "planning started", "goal_id": req.goal_id }))
}

pub fn build_http_routes(controller: BusController) -> Router<Option<PgPool>> {
    Router::new()
        .route("/health", get(|| async { "🧭 Planner Service healthy" }))
        .route("/plan", post(plan_handler))
        .layer(Extension(controller))
        .with_state(None::<PgPool>)
}