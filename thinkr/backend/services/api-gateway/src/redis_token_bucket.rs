use anyhow::Result;
use redis::aio::MultiplexedConnection;
use redis::RedisError;
use std::sync::Arc;

/// Token-bucket implemented in Redis using a Lua script for atomicity.
/// Keys: tb:{api_key}
#[derive(Clone)]
pub struct RedisTokenBucket {
    client: Arc<redis::Client>,
    conn: Arc<tokio::sync::Mutex<Option<MultiplexedConnection>>>,
    // lua script sha will be cached on first run
    script_sha: Arc<tokio::sync::Mutex<Option<String>>>,
}

const LUA_SCRIPT: &str = r#"
local key = KEYS[1]
local rate = tonumber(ARGV[1])
local capacity = tonumber(ARGV[2])
local now = tonumber(ARGV[3])
local requested = tonumber(ARGV[4])

local data = redis.call('HMGET', key, 'tokens', 'last')
local tokens = tonumber(data[1])
local last = tonumber(data[2])
if tokens == nil then tokens = capacity end
if last == nil then last = now end

local delta = math.max(0, now - last)
local fill = delta * rate
tokens = math.min(capacity, tokens + fill)

if tokens < requested then
  return {0, tokens}
else
  tokens = tokens - requested
  redis.call('HMSET', key, 'tokens', tokens, 'last', now)
  redis.call('EXPIRE', key, 3600)
  return {1, tokens}
end
"#;

impl RedisTokenBucket {
    pub async fn new(redis_url: &str) -> Result<Self, RedisError> {
        let client = redis::Client::open(redis_url)?;
        Ok(Self {
            client: Arc::new(client),
            conn: Arc::new(tokio::sync::Mutex::new(None)),
            script_sha: Arc::new(tokio::sync::Mutex::new(None)),
        })
    }

    async fn ensure_conn(&self) -> Result<MultiplexedConnection, RedisError> {
        let mut g = self.conn.lock().await;
        if let Some(c) = g.take() { return Ok(c); }
        let con = self.client.get_multiplexed_tokio_connection().await?;
        Ok(con)
    }

    async fn load_script(&self, con: &mut MultiplexedConnection) -> Result<String, RedisError> {
        let mut guard = self.script_sha.lock().await;
        if let Some(s) = guard.clone() { return Ok(s); }
        // SCRIPT LOAD
        let sha: String = redis::cmd("SCRIPT").arg("LOAD").arg(LUA_SCRIPT).query_async(con).await?;
        *guard = Some(sha.clone());
        Ok(sha)
    }

    /// Check and take 1 token from the bucket with given rate (tokens/sec) and capacity.
    pub async fn take(&self, api_key: &str, rate_per_sec: f64, capacity: f64) -> Result<bool, RedisError> {
        let mut con = self.ensure_conn().await?;
        let sha = self.load_script(&mut con).await?;
        // now as seconds
        let now = chrono::Utc::now().timestamp() as i64;
        let key = format!("tb:{}", api_key);
        let res: (i64, f64) = redis::cmd("EVALSHA")
            .arg(sha)
            .arg(1)
            .arg(key)
            .arg(rate_per_sec)
            .arg(capacity)
            .arg(now)
            .arg(1)
            .query_async(&mut con)
            .await?;
        // put conn back
        let mut guard = self.conn.lock().await;
        *guard = Some(con);
        Ok(res.0 == 1)
    }
}
