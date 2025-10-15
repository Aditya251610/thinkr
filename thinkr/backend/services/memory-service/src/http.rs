use axum::{Router, routing::{get, post}, Json, extract::State, extract::Path};
use tower_http::cors::CorsLayer;
use serde_json::json;
use sqlx::Row;
use uuid;
use crate::state::AppState;

fn generate_embedding(text: &str) -> Vec<f64> {
    // Simple hash-based embedding for demonstration
    // In production, use a real embedding model
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    let hash = hasher.finish();
    (0..384).map(|i| ((hash.wrapping_mul(i as u64 + 1)) % 10000) as f64 / 10000.0).collect()
}

pub fn build_http_routes() -> Router<AppState> {
    Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/events/latest", get(latest_events))
        .route("/events/:id", get(get_event_by_id))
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

async fn get_event_by_id(State(app): State<AppState>, Path(id): Path<String>) -> Json<serde_json::Value> {
    // If DB is available, query by id
    if let Some(pool) = &app.db {
        if let Ok(uuid) = uuid::Uuid::parse_str(&id) {
            let row = sqlx::query("SELECT id, created_at, event_type, payload FROM memory_events WHERE id = $1")
                .bind(uuid)
                .fetch_optional(pool)
                .await
                .unwrap_or(None);

            if let Some(row) = row {
                let id: sqlx::types::Uuid = row.try_get("id").unwrap();
                let created_at: chrono::DateTime<chrono::Utc> = row.try_get("created_at").unwrap();
                let event_type: String = row.try_get("event_type").unwrap();
                let payload: serde_json::Value = row.try_get("payload").unwrap();
                return Json(json!({
                    "id": id,
                    "created_at": created_at,
                    "event_type": event_type,
                    "payload": payload
                }));
            }
        }
        return Json(json!({"error": "Event not found"}));
    }

    // fallback: not supported for file
    Json(json!({"error": "Event lookup by ID requires database"}))
}

#[derive(serde::Deserialize)]
struct RecallRequest {
    query: String,
    limit: Option<i64>,
}

#[axum::debug_handler]
async fn recall(State(app): State<AppState>, Json(req): Json<serde_json::Value>) -> Json<serde_json::Value> {
    let query = req.get("query").and_then(|v| v.as_str()).unwrap_or("");
    let limit = req.get("limit").and_then(|v| v.as_u64()).unwrap_or(5) as i64;

    // If vector store is available, perform semantic search
    if let Some(vec_store) = &app.vector {
        let query_embedding = generate_embedding(query);
        match vec_store.search("memory", &query_embedding, limit as usize).await {
            Ok(results) => {
                // Parse Qdrant search response
                if let Some(result_array) = results.get("result").and_then(|r| r.as_array()) {
                    let formatted: Vec<serde_json::Value> = result_array.iter().filter_map(|point| {
                        let id = point.get("id")?;
                        let score = point.get("score")?;
                        let payload = point.get("payload")?;
                        Some(json!({
                            "id": id,
                            "similarity": score,
                            "content": payload
                        }))
                    }).collect();
                    return Json(json!({ "results": formatted }));
                } else {
                    // Fallback if response format is unexpected
                    return Json(json!({ "results": [] }));
                }
            }
            Err(e) => {
                tracing::error!(error=%e, "Vector search failed, falling back to text search");
            }
        }
    }

    // Fallback: simple text search in DB
    if let Some(pool) = &app.db {
        let rows = sqlx::query(
            "SELECT id, payload FROM memory_events 
             WHERE payload::text ILIKE $1 
             ORDER BY created_at DESC LIMIT $2"
        )
        .bind(format!("%{}%", query))
        .bind(limit)
        .fetch_all(pool)
        .await
        .unwrap_or_default();

        let results: Vec<serde_json::Value> = rows.into_iter().filter_map(|r| {
            let id: uuid::Uuid = r.try_get("id").ok()?;
            let payload: serde_json::Value = r.try_get("payload").ok()?;
            Some(json!({
                "id": id,
                "similarity": 1.0,  // No similarity for text search
                "content": payload
            }))
        }).collect();

        return Json(json!({ "results": results }));
    }

    // File fallback: return empty
    Json(json!({ "results": [] }))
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

    let event_id = if let Some(pool) = &app.db {
        match sqlx::query(
            "INSERT INTO memory_events (event_type, payload) VALUES ($1, $2) RETURNING id",
        )
        .bind(&event_type)
        .bind(serde_json::to_value(&payload).unwrap())
        .fetch_one(pool)
        .await
        {
            Ok(row) => {
                let id: sqlx::types::Uuid = row.try_get("id").unwrap();
                Some(id)
            }
            Err(e) => {
                tracing::error!(error=%e, "Failed to insert ingested event into Postgres");
                return Json(json!({"ok": false, "error": e.to_string()}));
            }
        }
    } else {
        None
    };

    // Generate embedding and upsert if vector store available
    if let Some(vec_store) = &app.vector {
        if let Some(id) = event_id {
            let text = serde_json::to_string(&payload).unwrap();
            let embedding = generate_embedding(&text);
            if let Err(e) = vec_store.upsert("memory", &id.to_string(), &embedding, &payload).await {
                tracing::error!(error=%e, "Failed to upsert embedding for ingested event");
            }
        }
    }

    if app.db.is_none() {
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
