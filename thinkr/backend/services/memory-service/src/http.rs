use axum::{Router, routing::{get, post}, Json, extract::State};
use tower_http::cors::CorsLayer;
use serde_json::json;
use sqlx::Row;
use crate::state::AppState;

pub fn build_http_routes() -> Router<AppState> {
    Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/events/latest", get(latest_events))
        .route("/recall", post(recall))
        .route("/events", post(ingest_event))
        .layer(CorsLayer::permissive())
}

async fn latest_events(State(app): State<AppState>) -> Json<serde_json::Value> {
    // If DB is available, read recent rows from memory_events
    if let Some(pool) = &app.db {
        let rows = sqlx::query("SELECT payload FROM memory_events ORDER BY created_at DESC LIMIT 50")
            .fetch_all(pool)
            .await
            .unwrap_or_default();

        let results: Vec<serde_json::Value> = rows.into_iter().filter_map(|r| r.try_get::<serde_json::Value, _>("payload").ok()).collect();
        return Json(json!({ "events": results }));
    }

    // fallback: read file
    let content = std::fs::read_to_string("data/memory/events.json").unwrap_or_else(|_| "[]".to_string());
    let arr: serde_json::Value = serde_json::from_str(&content).unwrap_or(json!([]));
    Json(json!({ "events": arr }))
}

#[derive(serde::Deserialize)]
struct RecallRequest {
    query: String,
    limit: Option<i64>,
}

#[axum::debug_handler]
async fn recall(State(app): State<AppState>, Json(req): Json<RecallRequest>) -> Json<serde_json::Value> {
    // If a vector store is configured, try semantic search via embeddings
    if let Some(vec_store) = &app.vector {
        // In this simple implementation we expect the client to send a precomputed embedding as JSON in the query field
        // Format: [0.1, 0.2, ...]
        if let Ok(vec_val) = serde_json::from_str::<Vec<f64>>(&req.query) {
            match vec_store.search("memory", &vec_val, req.limit.unwrap_or(10) as usize).await {
                Ok(res) => return Json(json!({ "results": res })),
                Err(e) => tracing::error!(error=%e, "VectorStore search failed"),
            }
        }
    }

    // naive keyword search in DB if available
    if let Some(pool) = &app.db {
        let limit = req.limit.unwrap_or(10) as i64;
        let rows = sqlx::query(
            "SELECT payload FROM memory_events WHERE payload::text ILIKE $1 ORDER BY created_at DESC LIMIT $2",
        )
        .bind(format!("%{}%", req.query))
        .bind(limit)
        .fetch_all(pool)
        .await
        .unwrap_or_default();

        let results: Vec<serde_json::Value> = rows.into_iter().filter_map(|r| r.try_get::<serde_json::Value, _>("payload").ok()).collect();
        return Json(json!({ "results": results }));
    }

    // fallback: search file
    let content = std::fs::read_to_string("data/memory/events.json").unwrap_or_else(|_| "[]".to_string());
    let arr: Vec<serde_json::Value> = serde_json::from_str(&content).unwrap_or_default();
    let query = req.query.to_lowercase();
    let mut matches: Vec<serde_json::Value> = arr.into_iter().filter(|v| {
        serde_json::to_string(v).unwrap_or_default().to_lowercase().contains(&query)
    }).collect();
    matches.truncate(req.limit.unwrap_or(10) as usize);
    Json(json!({ "results": matches }))
}

#[derive(serde::Deserialize)]
struct IngestEvent {
    event_type: Option<String>,
    payload: serde_json::Value,
}

#[axum::debug_handler]
async fn ingest_event(State(app): State<AppState>, Json(evt): Json<IngestEvent>) -> Json<serde_json::Value> {
    let event_type = evt.event_type.unwrap_or_else(|| "External".to_string());
    let payload = evt.payload;

    if let Some(pool) = &app.db {
        if let Err(e) = sqlx::query(
            "INSERT INTO memory_events (event_type, payload) VALUES ($1, $2)",
        )
        .bind(&event_type)
        .bind(serde_json::to_value(&payload).unwrap())
        .execute(pool)
        .await
        {
            tracing::error!(error=%e, "Failed to insert ingested event into Postgres");
            return Json(json!({"ok": false, "error": e.to_string()}));
        }
    } else {
        // Append to file fallback
        let serialized = json!({
            "timestamp": chrono::Utc::now().to_rfc3339(),
            "type": event_type,
            "payload": payload
        });

        if let Err(e) = super::append_json_line(&std::path::PathBuf::from("data/memory/events.json"), &serialized).await {
            tracing::error!(error=%e, "Failed to append ingested message to memory file");
            return Json(json!({"ok": false, "error": e.to_string()}));
        }
    }

    Json(json!({"ok": true}))
}
