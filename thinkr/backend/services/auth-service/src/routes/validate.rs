use axum::{extract::State, Json};
use serde::Deserialize;
use sqlx::PgPool;
use sha2::{Sha256, Digest};
use base64::{engine::general_purpose, Engine as _};
use chrono::Utc;
use crate::rate_limit::check_rate_limit;

#[derive(Deserialize)]
pub struct ValidateRequest {
    pub api_key: String,
}

pub async fn validate_key(
    State(pool): State<PgPool>,
    Json(payload): Json<ValidateRequest>,
) -> Json<serde_json::Value> {
    let mut hasher = Sha256::new();
    hasher.update(&payload.api_key);
    let hash = general_purpose::STANDARD.encode(hasher.finalize());

    use sqlx::Row;
    let row = sqlx::query(
        r#"
        SELECT 
            request_count, 
            request_limit, 
            active,
            expires_at
        FROM api_keys
        WHERE key_hash = $1
        "#
    )
    .bind(&hash)
    .fetch_optional(&pool)
    .await
    .unwrap();

    if let Some(row) = row {
    let request_count: i64 = row.get("request_count");
    let request_limit: i64 = row.get("request_limit");
        let active: bool = row.get("active");
        let expires_at: Option<chrono::NaiveDateTime> = row.try_get("expires_at").ok();
        let not_expired = expires_at
            .map(|t| t > Utc::now().naive_utc())
            .unwrap_or(true); // still allow internal non-expiring keys

        if active
            && request_count < request_limit
            && not_expired
            && check_rate_limit(&payload.api_key)
        {
            // increment usage count
            sqlx::query(
                "UPDATE api_keys SET request_count = request_count + 1 WHERE key_hash = $1"
            )
            .bind(&hash)
            .execute(&pool)
            .await
            .unwrap();

            return Json(serde_json::json!({ "valid": true }));
        }
    }

    Json(serde_json::json!({ "valid": false }))
}
