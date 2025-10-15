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
use tracing::{error, info, instrument};

pub mod bus;
pub use bus::{BusConfig, BusMessage, NeuralBus};
pub mod handler;
#[cfg(feature = "redis-transport")]
pub mod redis_transport;

/// The BusController wraps `NeuralBus` for ergonomic API use.
/// It manages handler spawning, message publishing, and graceful shutdown.
#[derive(Clone)]
pub struct BusController {
    bus: Arc<NeuralBus>,
}

impl BusController {
    /// Start a new bus with the given config and return a controller owning it.
    #[instrument(skip(config))]
    pub async fn start(config: BusConfig) -> anyhow::Result<Self> {
        let bus = NeuralBus::start(config).await;
        info!("✅ BusController started");
        Ok(BusController { bus })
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
