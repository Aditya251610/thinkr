use anyhow::Result;
use redis::AsyncCommands;
use redis::RedisError;
use redis::aio::MultiplexedConnection;
use std::sync::Arc;

/// Simple Redis-backed fixed-window counter using INCR and EXPIRE.
/// Keys: "rate:{api_key}:{window_epoch}" where window_epoch is unix minutes.
#[derive(Clone)]
pub struct RedisRateLimiter {
    client: Arc<redis::Client>,
    conn: Arc<tokio::sync::Mutex<Option<MultiplexedConnection>>>,
}

impl RedisRateLimiter {
    pub async fn new(redis_url: &str) -> Result<Self, RedisError> {
        let client = redis::Client::open(redis_url)?;
        Ok(Self { client: Arc::new(client), conn: Arc::new(tokio::sync::Mutex::new(None)) })
    }

    async fn ensure_conn(&self) -> Result<MultiplexedConnection, RedisError> {
        let mut guard = self.conn.lock().await;
        if let Some(c) = guard.take() {
            return Ok(c);
        }
        let con = self.client.get_multiplexed_tokio_connection().await?;
        Ok(con)
    }

    /// Check and increment for the current minute window. Returns true if allowed.
    pub async fn check_and_incr(&self, api_key: &str, limit_per_minute: u64) -> Result<bool, RedisError> {
        let window = chrono::Utc::now().timestamp() / 60;
        let key = format!("rate:{}:{}", api_key, window);
    let mut conn = self.ensure_conn().await?;
        // Use atomic INCR + EXPIRE. If we get 1, set expire to 61 seconds.
        let val: i64 = conn.incr(&key, 1i64).await?;
        if val == 1 {
            let _ : () = conn.expire(&key, 61).await?;
        }
    // put connection back (multiplexed connections are cloneable via wrapping in Option)
    let mut guard = self.conn.lock().await;
    *guard = Some(conn);
        Ok((val as u64) <= limit_per_minute)
    }
}
