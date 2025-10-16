//! neuralbus/src/lib.rs
//!
//! High-level NeuralBus controller and handler helpers.
//!
//! - Builds on `bus.rs` (NeuralBus + BusMessage).
//! - Provides `BusController` which owns the bus instance and lets you
//!   spawn named async handlers that react to bus messages.
//! - Includes convenience helpers for starting a default bus, publishing messages,
//!   and shutting down gracefully.

use std::sync::Arc;
use tokio::sync::broadcast;
use tracing::{debug, error, info, instrument};

pub mod bus;
pub use bus::{BusConfig, BusMessage, NeuralBus};
pub mod handler;
pub mod redis_transport;
use redis_transport::RedisTransport;

/// The BusController wraps `NeuralBus` for ergonomic API use.
/// It manages handler spawning, message publishing, and graceful shutdown.
#[derive(Clone)]
pub struct BusController {
    bus: Arc<NeuralBus>,
    redis_transport: Option<Arc<RedisTransport>>,
}

impl BusController {
    /// Start a new bus with the given config and return a controller owning it.
    /// If redis_url and service_name are provided, enables distributed messaging via Redis.
    #[instrument(skip(config))]
    pub async fn start(config: BusConfig) -> anyhow::Result<Self> {
        Self::start_with_redis(config, None, None, None).await
    }

    /// Start a new bus with Redis transport for distributed messaging.
    /// Uses 'thinkr:bus:workflow' channel for workflow events (GoalSubmitted, GoalUpdate, ExecutionResult)
    /// Heartbeat/CognitiveEvents should use a separate channel if needed to prevent overload
    #[instrument(skip(config, redis_url, service_name, redis_channel))]
    pub async fn start_with_redis(
        config: BusConfig,
        redis_url: Option<String>,
        service_name: Option<String>,
        redis_channel: Option<String>,
    ) -> anyhow::Result<Self> {
        let bus = NeuralBus::start(config).await;
        
        // Clone service_name before it's moved
        let service_name_for_bridge = service_name.clone();
        
        let redis_transport = if let (Some(url), Some(name)) = (redis_url, service_name) {
            // Default to workflow channel for core events
            let channel = redis_channel.unwrap_or_else(|| "thinkr:bus:workflow".to_string());
            match RedisTransport::new(&url, &channel, &name).await {
                Ok(transport) => {
                    info!(service = %name, channel = %channel, "✅ Redis transport initialized");
                    Some(Arc::new(transport))
                }
                Err(e) => {
                    error!(error = %e, "Failed to initialize Redis transport, running in local-only mode");
                    None
                }
            }
        } else {
            info!("⚠️ No Redis configuration provided, running in local-only mode");
            None
        };

        let controller = BusController { 
            bus: bus.clone(),
            redis_transport: redis_transport.clone(),
        };

        // If Redis transport is enabled, spawn bridge tasks
        if let Some(transport) = redis_transport {
            // Task 1: Subscribe to local bus and publish to Redis
            // Use a simple deduplication mechanism: track recently seen message hashes
            use std::collections::HashSet;
            use std::sync::Arc;
            use tokio::sync::Mutex;
            
            let recently_published: Arc<Mutex<HashSet<u64>>> = Arc::new(Mutex::new(HashSet::new()));
            let recently_received: Arc<Mutex<HashSet<u64>>> = Arc::new(Mutex::new(HashSet::new()));
            
            let bus_clone = bus.clone();
            let transport_clone = transport.clone();
            let recently_published_clone = recently_published.clone();
            let recently_received_clone = recently_received.clone();
            
            tokio::spawn(async move {
                let mut rx = bus_clone.subscribe();
                info!("🔄 Starting Redis publisher bridge (workflow messages only)");
                loop {
                    match rx.recv().await {
                        Ok(msg_arc) => {
                            // FILTER: Only publish workflow-critical messages to Redis
                            // Skip CognitiveEvent (heartbeats) and Control messages to reduce load
                            let should_publish = match &*msg_arc {
                                BusMessage::GoalSubmitted { .. } => true,
                                BusMessage::GoalUpdate { .. } => true,
                                BusMessage::ExecutionResult { .. } => true,
                                BusMessage::CognitiveEvent { .. } => false,  // Skip heartbeats
                                BusMessage::Control { .. } => false,         // Skip control messages
                            };
                            
                            if !should_publish {
                                continue; // Skip this message
                            }
                            
                            // Serialize to check hash
                            let json = match serde_json::to_value(&*msg_arc) {
                                Ok(v) => v,
                                Err(e) => {
                                    error!(error = %e, "Failed to serialize message for Redis");
                                    continue;
                                }
                            };
                            
                            // Compute hash for deduplication
                            let msg_hash = {
                                use std::collections::hash_map::DefaultHasher;
                                use std::hash::{Hash, Hasher};
                                let mut hasher = DefaultHasher::new();
                                json.to_string().hash(&mut hasher);
                                hasher.finish()
                            };
                            
                            // Check if this message was recently received from Redis
                            {
                                let mut received = recently_received_clone.lock().await;
                                if received.contains(&msg_hash) {
                                    debug!(message_type = msg_arc.kind(), "Skipping re-publish of Redis-sourced message");
                                    received.remove(&msg_hash); // Clean up
                                    continue;
                                }
                            }
                            
                            // Mark as published
                            {
                                let mut published = recently_published_clone.lock().await;
                                published.insert(msg_hash);
                                // Keep set bounded (max 100 entries)
                                if published.len() > 100 {
                                    published.clear();
                                }
                            }
                            
                            // Publish to Redis
                            if let Err(e) = transport_clone.publish(&json).await {
                                error!(error = %e, message_type = msg_arc.kind(), "Failed to publish to Redis");
                            } else {
                                debug!(message_type = msg_arc.kind(), "📤 Published to Redis");
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(n)) => {
                            error!(dropped = n, "⚠️ Redis publisher lagged");
                        }
                        Err(broadcast::error::RecvError::Closed) => {
                            info!("🧹 Redis publisher bridge closed");
                            break;
                        }
                    }
                }
            });

            // Task 2: Subscribe from Redis and inject into local bus
            let bus_clone = bus.clone();
            let transport_clone = transport.clone();
            let service_name_clone = service_name_for_bridge.clone();
            let recently_received_clone = recently_received.clone();
            
            tokio::spawn(async move {
                info!("🔄 Starting Redis subscriber bridge");
                let _ = transport_clone.subscribe_loop(move |json_value| {
                    let bus = bus_clone.clone();
                    let service_name = service_name_clone.clone();
                    let recently_received = recently_received_clone.clone();
                    
                    tokio::spawn(async move {
                        // Extract payload from Redis envelope
                        let payload = json_value.get("payload").unwrap_or(&json_value);
                        
                        // Check origin to prevent loops (redundant with RedisTransport filter, but extra safety)
                        if let Some(origin) = json_value.get("origin").and_then(|v| v.as_str()) {
                            if let Some(ref svc_name) = service_name {
                                if origin == svc_name {
                                    debug!("Skipping message from self (origin: {})", origin);
                                    return;
                                }
                            }
                        }
                        
                        // Deserialize into BusMessage
                        match serde_json::from_value::<BusMessage>(payload.clone()) {
                            Ok(message) => {
                                // Compute hash to mark as received
                                let msg_hash = {
                                    use std::collections::hash_map::DefaultHasher;
                                    use std::hash::{Hash, Hasher};
                                    let mut hasher = DefaultHasher::new();
                                    payload.to_string().hash(&mut hasher);
                                    hasher.finish()
                                };
                                
                                // Mark as recently received so publisher bridge won't re-publish it
                                {
                                    let mut received = recently_received.lock().await;
                                    received.insert(msg_hash);
                                    // Keep set bounded
                                    if received.len() > 100 {
                                        received.clear();
                                    }
                                }
                                
                                debug!(message_type = message.kind(), "📥 Received from Redis, notifying local handlers");
                                // Inject into local bus for handlers to process
                                if let Err(e) = bus.publish(message, false).await {
                                    error!(error = %e, "Failed to inject Redis message into local bus");
                                }
                            }
                            Err(e) => {
                                error!(error = %e, "Failed to deserialize message from Redis");
                            }
                        }
                    })
                }).await;
                info!("🧹 Redis subscriber bridge closed");
            });
        }

        info!("✅ BusController started");
        Ok(controller)
    }

    /// Publish a message without expecting a reply.
    #[instrument(skip(self, message))]
    pub async fn publish(&self, message: BusMessage) -> anyhow::Result<()> {
        self.bus
            .publish(message, false)
            .await
            .map(|_| ()) // ✅ Discard Option<Value> and return ()
            .map_err(|e| anyhow::anyhow!("Bus publish failed: {}", e))
    }

    /// Publish a message and wait for a reply (request-response).
    #[instrument(skip(self, message))]
    pub async fn publish_request(
        &self,
        message: BusMessage,
        timeout_ms: Option<u64>,
    ) -> anyhow::Result<serde_json::Value> {
        self.bus
            .publish_with_reply(message, timeout_ms)
            .await
            .map_err(|e| anyhow::anyhow!("Bus publish_with_reply failed: {}", e))
    }

    /// Spawn a handler task that receives all messages from the bus and
    /// calls the provided async function `handler`.
    ///
    /// Example:
    /// ```rust
    /// controller.spawn_handler("logger", |msg| async move {
    ///     tracing::info!("Handler received message: {:?}", msg);
    /// }).await;
    /// ```
    pub async fn spawn_handler<F, Fut>(&self, name: &str, handler: F)
    where
        F: Fn(Arc<BusMessage>) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = ()> + Send + 'static,
    {
        let mut rx = self.bus.subscribe();
        let name = name.to_string();

        tokio::spawn(async move {
            info!(handler = %name, "🧩 Handler started");
            loop {
                match rx.recv().await {
                    Ok(msg_arc) => {
                        handler(msg_arc).await;
                    }
                    Err(broadcast::error::RecvError::Lagged(n)) => {
                        error!(handler = %name, dropped = n, "⚠️ Handler lagged ({} messages dropped)", n);
                    }
                    Err(broadcast::error::RecvError::Closed) => {
                        info!(handler = %name, "🧹 Handler channel closed, exiting...");
                        break;
                    }
                }
            }
            info!(handler = %name, "🛑 Handler exited cleanly");
        });
    }

    /// Gracefully shutdown the underlying bus.
    pub async fn shutdown(self) {
        info!("🧠 BusController initiating shutdown...");
        self.bus.shutdown().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use tokio::time::{sleep, timeout, Duration};

    #[tokio::test]
    async fn test_controller_publish_and_handler() {
        let cfg = BusConfig {
            inbound_capacity: 32,
            subscriber_capacity: 16,
            send_timeout_ms: 200,
        };
        let controller = BusController::start(cfg).await.unwrap();

        let handled = Arc::new(AtomicBool::new(false));
        let flag = handled.clone();

        controller
            .spawn_handler("ping_handler", move |msg| {
                let flag = flag.clone();
                async move {
                    match &*msg {
                        BusMessage::CognitiveEvent { event } => {
                            if event.get("name") == Some(&json!("ping")) {
                                flag.store(true, Ordering::SeqCst);
                            }
                        }
                        _ => {}
                    }
                }
            })
            .await;

        controller
            .publish(BusMessage::CognitiveEvent {
                event: json!({"name": "ping", "value": 42}),
            })
            .await
            .expect("publish should succeed");

        let res = timeout(Duration::from_secs(1), async {
            while !handled.load(Ordering::SeqCst) {
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await;
        assert!(res.is_ok(), "handler did not run within timeout");

        controller.shutdown().await;
    }
}
