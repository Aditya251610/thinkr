use sqlx::{PgPool, postgres::PgPoolOptions};
use anyhow::Result;

pub async fn init_db(database_url: &str) -> Result<PgPool> {
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(database_url)
        .await?;

    // Postgres table DDL (id SERIAL, timestamptz)
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS api_keys (
            id SERIAL PRIMARY KEY,
            user_id TEXT NOT NULL,
            key_hash TEXT NOT NULL,
            key_prefix TEXT NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            expires_at TIMESTAMPTZ,
            request_limit BIGINT DEFAULT 1000,
            request_count BIGINT DEFAULT 0,
            active BOOLEAN DEFAULT true
        );
        "#,
    )
    .execute(&pool)
    .await?;

    Ok(pool)
}
