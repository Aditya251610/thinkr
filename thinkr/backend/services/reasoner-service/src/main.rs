use anyhow::Result;
use chrono::Utc;
use common::config::Settings;
use common::utils::logger;
use neuralbus::{BusConfig, BusController, BusMessage};
use once_cell::sync::Lazy;
mod http;
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::time::{sleep, Duration, Instant};
use tokio::sync::Mutex as TokioMutex;
use tracing::{error, info, warn};

/// Heartbeat interval (seconds) - Increased to reduce message volume
const HEARTBEAT_INTERVAL_SECS: u64 = 60;
/// Retry attempts for publishing
const PUBLISH_RETRIES: usize = 3;
/// Delay between publish retries
const PUBLISH_RETRY_DELAY_MS: u64 = 200;

/// A small in-memory stats struct for demonstration (wrap in tokio::sync::Mutex when shared).
#[derive(Default)]
struct ReasonerStats {
    executions_total: u64,
    executions_failed: u64,
}

impl ReasonerStats {
    fn record_exec(&mut self, success: bool) {
        self.executions_total += 1;
        if !success {
            self.executions_failed += 1;
        }
    }

    fn failure_rate(&self) -> f64 {
        if self.executions_total == 0 {
            0.0
        } else {
            self.executions_failed as f64 / self.executions_total as f64
        }
    }

    fn summary(&self) -> Value {
        json!({
            "executions_total": self.executions_total,
            "executions_failed": self.executions_failed,
            "failure_rate": self.failure_rate()
        })
    }
}

/// Shared async-safe last-heartbeat timestamp.
/// Use tokio::sync::Mutex so guards are `Send`.
static LAST_HB: Lazy<TokioMutex<Option<Instant>>> =
    Lazy::new(|| TokioMutex::new(None));

#[tokio::main]
async fn main() -> Result<()> {
    // Init logging and settings
    logger::init_logger();
    let settings = Settings::load()?;
    info!(
        "🧠 Reasoner Service starting: app_name={} env={} port={}",
        settings.app_name, settings.environment, settings.port
    );

    // Start bus controller with Redis transport
    let redis_url = std::env::var("REDIS_URL").unwrap_or_else(|_| "redis://localhost:6379".to_string());
    let controller = BusController::start_with_redis(
        BusConfig {
            inbound_capacity: 1024,
            subscriber_capacity: 256,
            send_timeout_ms: 500,
        },
        Some(redis_url),
        Some("reasoner".to_string()),
        Some("thinkr:bus:workflow".to_string()),  // Use workflow channel
    )
    .await?;
    info!("✅ BusController started for Reasoner Service with Redis transport");

    // Shared stats (wrapped in an Arc<Mutex<_>> to share with handlers)
    let stats = Arc::new(TokioMutex::new(ReasonerStats::default()));

    // --- Step 1.5: Start Axum HTTP server ---
    let http_port = settings.port;
    let stats_for_http = stats.clone();
    tokio::spawn(async move {
        let app = http::build_http_routes(stats_for_http);
        let addr = std::net::SocketAddr::from(([0, 0, 0, 0], http_port));
        axum::serve(
            tokio::net::TcpListener::bind(addr).await.unwrap(),
            app,
        )
        .await
        .unwrap();
    });

    // Spawn an observer handler that watches bus messages and occasionally emits control signals
    {
        // clone for handler registration
        let ctrl_for_handler = controller.clone();
        let stats_for_handler = stats.clone();

        // spawn_handler requires a controller value (we clone before calling spawn_handler)
        ctrl_for_handler
            .clone()
            .spawn_handler("reasoner-observer", move |msg| {
                let ctrl = ctrl_for_handler.clone();
                let stats = stats_for_handler.clone();

                async move {
                    // Quick ignore: don't react to our own service cognitive events if desired
                    if let BusMessage::CognitiveEvent { event } = &*msg {
                        if event
                            .get("service")
                            .and_then(|v| v.as_str())
                            .map(|s| s == "reasoner")
                            .unwrap_or(false)
                        {
                            // ignore our own reasoner heartbeats/events
                            return;
                        }
                    }

                    // Inspect message and update stats
                    match &*msg {
                        BusMessage::ExecutionResult { result } => {
                            // assume result.status exists and is "completed" or "failed"
                            let success = result
                                .get("status")
                                .and_then(|v| v.as_str())
                                .map(|s| s == "completed")
                                .unwrap_or(false);

                            {
                                let mut s = stats.lock().await;
                                s.record_exec(success);
                            }
                        }
                        BusMessage::GoalUpdate { goal_id, .. } => {
                            info!(%goal_id, "🧠 Reasoner observed GoalUpdate");
                        }
                        BusMessage::Control { command, metadata } => {
                            info!(?command, ?metadata, "🧠 Reasoner received control command");
                            if command == "replan" {
                                // Trigger replanning logic, e.g., publish a new goal or adjust strategy
                                let replan_msg = BusMessage::CognitiveEvent {
                                    event: json!({
                                        "service": "reasoner",
                                        "message": "Replanning initiated due to control command",
                                        "metadata": metadata
                                    }),
                                };
                                if let Err(e) = publish_with_retry(&ctrl, replan_msg).await {
                                    error!(error = %e, "Failed to publish replan event");
                                }
                            }
                        }
                        _ => {}
                    }

                    // Heartbeat rate limiting + maybe trigger a replan if failure rate high
                    let mut should_send_hb = false;
                    {
                        let mut last = LAST_HB.lock().await;
                        let now = Instant::now();
                        if last
                            .map(|t| now.duration_since(t) > Duration::from_secs(HEARTBEAT_INTERVAL_SECS))
                            .unwrap_or(true)
                        {
                            // update last heartbeat timestamp
                            *last = Some(now);
                            should_send_hb = true;
                        }
                        // `last` guard will be dropped here at scope end before awaiting further
                    }

                    if should_send_hb {
                        // Compose heartbeat event
                        let hb = json!({
                            "service": "reasoner",
                            "message": "heartbeat",
                            "timestamp": Utc::now().to_rfc3339()
                        });

                        if let Err(e) = publish_with_retry(&ctrl, BusMessage::CognitiveEvent { event: hb }).await {
                            warn!(error = %e, "Failed to publish reasoner heartbeat");
                        }

                        // Check aggregated stats and issue control if needed
                        let maybe_control = {
                            let s = stats.lock().await;
                            let rate = s.failure_rate();
                            if rate > 0.20 && s.executions_total >= 5 {
                                // If failure rate >20% and we have at least 5 executions, trigger replanning
                                let summary = s.summary();
                                let metadata = Some(json!({
                                    "reason": format!("High failure rate {:.2}%", rate * 100.0),
                                    "failure_rate": rate,
                                    "timestamp": Utc::now().to_rfc3339(),
                                    "summary": summary
                                }));
                                Some((json!({"cmd": "replan"}), metadata))
                            } else {
                                None
                            }
                        };

                        if let Some((cmd, metadata)) = maybe_control {
                            let control_msg = BusMessage::Control {
                                    command: cmd.to_string(),
                                metadata,
                            };
                            if let Err(e) = publish_with_retry(&ctrl, control_msg).await {
                                error!(error = %e, "Failed to publish control message from reasoner");
                            } else {
                                info!("📢 Reasoner requested replanning due to high failure rate");
                            }
                        }
                    }
                }
            })
            .await;
    }

    info!("✅ Reasoner handler registered");
    // Broadcast a startup cognitive event
    let startup = json!({
        "service": "reasoner",
        "message": "Reasoner service online",
        "timestamp": Utc::now().to_rfc3339()
    });

    controller
        .publish(BusMessage::CognitiveEvent { event: startup })
        .await
        .ok();

    info!("🟢 Reasoner Service running — press Ctrl+C to stop.");

    // Simple service loop: periodic cognitive events and graceful shutdown on Ctrl+C
    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                info!("🛑 Ctrl+C received — shutting down Reasoner Service");
                break;
            }
            _ = sleep(Duration::from_secs(HEARTBEAT_INTERVAL_SECS)) => {
                // periodic internal thinking event (non-blocking publish)
                let evt = json!({
                    "service": "reasoner",
                    "message": "thinking...",
                    "timestamp": Utc::now().to_rfc3339()
                });
                let _ = controller.publish(BusMessage::CognitiveEvent { event: evt }).await;
            }
        }
    }

    // Shutdown
    controller.shutdown().await;
    info!("✔ Reasoner Service stopped cleanly");
    Ok(())
}

/// Try to publish up to N times with small delays. Returns Err on final failure.
async fn publish_with_retry(ctrl: &BusController, msg: BusMessage) -> anyhow::Result<()> {
    for attempt in 0..PUBLISH_RETRIES {
        match ctrl.publish(msg.clone()).await {
            Ok(_) => return Ok(()),
            Err(e) => {
                if attempt + 1 >= PUBLISH_RETRIES {
                    return Err(anyhow::anyhow!("publish failed after retries: {}", e));
                } else {
                    // small backoff
                    sleep(Duration::from_millis(PUBLISH_RETRY_DELAY_MS)).await;
                }
            }
        }
    }
    Err(anyhow::anyhow!("unreachable publish_with_retry path"))
}
