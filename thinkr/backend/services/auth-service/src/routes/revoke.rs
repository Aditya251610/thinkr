use axum::{extract::State, Json};
use serde::Deserialize;
use sqlx::PgPool;
use serde_json::json;

#[derive(Deserialize)]
pub struct RevokeRequest {
    pub api_key_prefix: String,
}

pub async fn revoke_key(
    State(pool): State<PgPool>,
    Json(payload): Json<RevokeRequest>,
) -> Json<serde_json::Value> {
    sqlx::query("UPDATE api_keys SET active = false WHERE key_prefix = $1")
        .bind(&payload.api_key_prefix)
        .execute(&pool)
        .await
        .expect("revoke failed");

    Json(json!({ "revoked": true }))
}
