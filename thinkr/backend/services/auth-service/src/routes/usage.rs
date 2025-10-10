use axum::{extract::State, Json};
use serde::Deserialize;
use sqlx::PgPool;
use sha2::{Sha256, Digest};
use base64::{engine::general_purpose, Engine as _};

#[derive(Deserialize)]
pub struct UsageRequest {
    pub api_key: String,
}

pub async fn get_usage(
    State(pool): State<PgPool>,
    Json(payload): Json<UsageRequest>,
) -> Json<serde_json::Value> {
    let mut hasher = Sha256::new();
    hasher.update(&payload.api_key);
    let hash = general_purpose::STANDARD.encode(hasher.finalize());

    let row = sqlx::query(
        "SELECT user_id, key_prefix, request_count, request_limit, active, created_at, expires_at \
         FROM api_keys WHERE key_hash = $1"
    )
    .bind(&hash)
    .fetch_optional(&pool)
    .await
    .unwrap();

    if let Some(row) = row {
        use sqlx::Row;
    let request_limit: i64 = row.get("request_limit");
    let request_count: i64 = row.get("request_count");
        return Json(serde_json::json!({
            "user_id": row.get::<String, _>("user_id"),
            "key_prefix": row.get::<String, _>("key_prefix"),
            "requests_made": request_count,
            "limit": request_limit,
            "remaining": request_limit - request_count,
            "active": row.get::<bool, _>("active"),
            "created_at": row.get::<chrono::NaiveDateTime, _>("created_at"),
            "expires_at": row.try_get::<Option<chrono::NaiveDateTime>, _>("expires_at").ok(),
        }));
    }

    Json(serde_json::json!({"error": "Invalid API key"}))
}
