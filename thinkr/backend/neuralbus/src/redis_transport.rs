use tracing::{info, error};
use serde_json::Value;
use futures_util::StreamExt;
use std::time::Duration;
use tokio::time::sleep;

pub struct RedisTransport {
    client: redis::Client,
    channel: String,
    service_name: String,
}

impl RedisTransport {
    pub async fn new(redis_url: &str, channel: &str, service_name: &str) -> anyhow::Result<Self> {
        let client = redis::Client::open(redis_url)?;
        Ok(Self { client, channel: channel.to_string(), service_name: service_name.to_string() })
    }

    /// Publish a generic JSON message to the configured channel
    pub async fn publish(&self, msg: &Value) -> anyhow::Result<()> {
        // Use multiplexed connection for better stability
        let mut conn = self.client.get_multiplexed_async_connection().await?;
        // Wrap with envelope including origin and timestamp
        let mut envelope = serde_json::Map::new();
        envelope.insert("origin".to_string(), Value::String(self.service_name.clone()));
        envelope.insert("timestamp".to_string(), Value::String(chrono::Utc::now().to_rfc3339()));
        envelope.insert("payload".to_string(), msg.clone());
        let payload = serde_json::to_string(&Value::Object(envelope))?;
        let _: () = redis::cmd("PUBLISH").arg(&self.channel).arg(payload).query_async(&mut conn).await?;
        Ok(())
    }

    /// Subscribe and stream messages; calls the provided handler for each message
    pub async fn subscribe_loop<F>(&self, mut handler: F) -> anyhow::Result<()>
    where
        F: FnMut(Value) -> tokio::task::JoinHandle<()> + Send + 'static,
    {
        let mut backoff_secs = 1u64;
        loop {
            // For pub/sub, we still need get_async_connection which supports into_pubsub()
            // Multiplexed connections don't support pub/sub mode
            match self.client.get_async_connection().await {
                Ok(conn) => {
                    let mut pubsub = conn.into_pubsub();
                    if let Err(e) = pubsub.subscribe(&self.channel).await {
                        error!(error=%e, channel=%self.channel, "Failed to subscribe to Redis channel");
                        // fall through to reconnect/backoff
                    } else {
                        info!(channel = %self.channel, "Subscribed to Redis channel");
                        // reset backoff on successful subscribe
                        backoff_secs = 1;
                        loop {
                            match pubsub.on_message().next().await {
                                Some(msg) => {
                                    let payload: String = match msg.get_payload() {
                                        Ok(p) => p,
                                        Err(e) => { error!(error=%e, "Failed to read pubsub payload"); continue; }
                                    };
                                    match serde_json::from_str::<Value>(&payload) {
                                        Ok(json) => {
                                            // Filter out self-origin messages to prevent loops
                                            if let Some(origin) = json.get("origin").and_then(|v| v.as_str()) {
                                                if origin == self.service_name {
                                                    // skip messages originating from this instance
                                                    continue;
                                                }
                                            }
                                            // spawn handler (ignore the handle)
                                            handler(json);
                                        }
                                        Err(e) => error!(error=%e, "Invalid JSON from Redis pubsub payload"),
                                    }
                                }
                                None => {
                                    // Stream ended; break to reconnect
                                    break;
                                }
                            }
                        }
                    }
                }
                Err(e) => {
                    error!(error=%e, "Failed to connect to Redis for pubsub");
                }
            }

            // reconnect/backoff
            let wait = std::cmp::min(backoff_secs, 60);
            info!(wait_secs = wait, "Redis pubsub reconnect in {} seconds", wait);
            sleep(Duration::from_secs(wait)).await;
            backoff_secs = std::cmp::min(backoff_secs * 2, 60);
        }
    }
}
