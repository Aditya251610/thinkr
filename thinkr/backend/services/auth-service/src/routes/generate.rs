use axum::{extract::State, Json};
use chrono::{Utc, Duration};
use serde::Deserialize;
use sqlx::PgPool;
use crate::utils::generate_api_key;

#[derive(Deserialize)]
pub struct GenerateRequest {
    pub user_id: String,
    pub request_limit: Option<i64>,
    pub expires_in_days: Option<i64>, // ✅ new optional field
}

pub async fn generate_key(
    State(pool): State<PgPool>,
    Json(payload): Json<GenerateRequest>,
) -> Json<serde_json::Value> {
    let (api_key, hash, prefix) = generate_api_key();
    let limit = payload.request_limit.unwrap_or(1000);
    let expires_in_days = payload.expires_in_days.unwrap_or(30); // default 30 days
    let expires_at = Utc::now() + Duration::days(expires_in_days);

    sqlx::query!(
        "INSERT INTO api_keys (user_id, key_hash, key_prefix, created_at, expires_at, request_limit, active)
        VALUES ($1, $2, $3, $4, $5, $6, TRUE)",
        payload.user_id,
        hash,
        prefix,
        Utc::now(),
        expires_at,
        limit
    )
    .execute(&pool)
    .await
    .unwrap();


    Json(serde_json::json!({
        "api_key": api_key,
        "limit": limit,
        "expires_at": expires_at,
        "message": format!(
            "API key created successfully (expires in {} days). Store this key securely — it will not be shown again.",
            expires_in_days
        )
    }))
}
