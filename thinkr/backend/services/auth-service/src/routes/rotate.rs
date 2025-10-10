use axum::{extract::State, Json};
use serde::Deserialize;
use sqlx::PgPool;
use chrono::Utc;
use crate::utils::generate_api_key;

#[derive(Deserialize)]
pub struct RotateRequest {
    pub user_id: String,
    pub old_prefix: String,
}

pub async fn rotate_key(
    State(pool): State<PgPool>,
    Json(payload): Json<RotateRequest>,
) -> Json<serde_json::Value> {
    // Deactivate the old key
    sqlx::query("UPDATE api_keys SET active = false WHERE user_id = $1 AND key_prefix = $2")
        .bind(&payload.user_id)
        .bind(&payload.old_prefix)
        .execute(&pool)
        .await
        .unwrap();

    // Generate and insert a new key
    let (api_key, hash, prefix) = generate_api_key();
    let limit = 1000;
    sqlx::query(
        "INSERT INTO api_keys (user_id, key_hash, key_prefix, created_at, request_limit) \
         VALUES ($1, $2, $3, $4, $5)"
    )
    .bind(&payload.user_id)
    .bind(&hash)
    .bind(&prefix)
    .bind(Utc::now().naive_utc())
    .bind(limit)
    .execute(&pool)
    .await
    .unwrap();

    Json(serde_json::json!({
        "new_api_key": api_key,
        "limit": limit,
        "message": "Old key revoked, new key issued. Store this securely."
    }))
}
