use axum::{extract::State, Json};
use sqlx::Row;
use serde::Deserialize;
use sqlx::PgPool;

#[derive(Deserialize)]
pub struct ListRequest {
    pub user_id: String,
}

pub async fn list_keys(
    State(pool): State<PgPool>,
    Json(payload): Json<ListRequest>,
) -> Json<serde_json::Value> {
    let rows = sqlx::query(
        "SELECT key_prefix, created_at, expires_at, request_limit, request_count, active \
         FROM api_keys WHERE user_id = $1 ORDER BY created_at DESC"
    )
    .bind(&payload.user_id)
    .fetch_all(&pool)
    .await
    .unwrap();

    // Map rows to JSON manually since sqlx::query returns Row, not a struct
    let keys: Vec<_> = rows.iter().map(|row| {
        serde_json::json!({
            "key_prefix": row.get::<String, _>("key_prefix"),
            "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
            "expires_at": row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("expires_at").ok(),
            "request_limit": row.get::<i64, _>("request_limit"),
            "request_count": row.get::<i64, _>("request_count"),
            "active": row.get::<bool, _>("active"),
        })
    }).collect();

    Json(serde_json::json!({ "keys": keys }))
}
