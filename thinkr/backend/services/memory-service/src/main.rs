use anyhow::Result;
use serde_json::json;
use std::{fs, path::PathBuf};
use tokio::{
    fs::OpenOptions,
    io::AsyncWriteExt,
    time::{sleep, Duration},
};
use tracing::{error, info};

use dotenvy::dotenv;
use sqlx::{PgPool, postgres::PgPoolOptions, Row};

use common::config::Settings;
use common::utils::logger;
use common::qdrant::QdrantClient;
use common::vector_store::QdrantStore;
use neuralbus::{BusConfig, BusController, BusMessage};
mod http;
mod state;
use state::AppState;

fn generate_embedding(text: &str) -> Vec<f64> {
    // Simple hash-based embedding for demonstration
    // In production, use a real embedding model
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    let hash = hasher.finish();
    (0..384).map(|i| ((hash.wrapping_mul(i as u64 + 1)) % 10000) as f64 / 10000.0).collect()
}

#[tokio::main]
async fn main() -> Result<()> {
    // --- Step 1: Initialize logging ---
    logger::init_logger();
    let settings = Settings::load()?;
    info!(
        "🧠 Memory Service starting: app_name={} env={} port={}",
        settings.app_name, settings.environment, settings.port
    );

    // --- Step 1.5: Connect to Postgres (optional) ---
    dotenv().ok();
    let database_url = std::env::var("DATABASE_URL").unwrap_or_default();
    let pool = if database_url.is_empty() {
        info!("No DATABASE_URL provided, running with file-only persistence");
        None
    } else {
        match PgPoolOptions::new()
            .max_connections(5)
            .acquire_timeout(std::time::Duration::from_secs(60))
            .connect(&database_url).await {
            Ok(p) => {
                info!("Connected to Postgres at {}", database_url);
                // Ensure table exists
                if let Err(e) = sqlx::query(
                    "CREATE TABLE IF NOT EXISTS memory_events (
                        id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
                        created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
                        event_type TEXT NOT NULL,
                        payload JSONB NOT NULL
                    )",
                )
                .execute(&p)
                .await
                {
                    error!(error = %e, "Failed to create memory_events table");
                }
                Some(p)
            }
            Err(e) => {
                error!(error = %e, "Failed to connect to Postgres (DATABASE_URL={})", database_url);
                None
            }
        }
    };

    // --- Step 1.6: Initialize Qdrant vector store (MOVED OUT OF HTTP SCOPE) ---
    let qdrant_url = std::env::var("QDRANT_URL").unwrap_or_else(|_| "http://localhost:6333".to_string());
    let qdrant_key = std::env::var("QDRANT_API_KEY").ok();
    let vector_store = if qdrant_url.is_empty() {
        info!("No QDRANT_URL provided, running without vector storage");
        None
    } else {
        let client = if let Some(k) = qdrant_key.as_deref() { 
            QdrantClient::with_key(&qdrant_url, Some(k)) 
        } else { 
            QdrantClient::new(&qdrant_url) 
        };
        
        // Ensure the memory collection exists
        if let Err(e) = client.ensure_collection("memory", 384).await {
            error!(error = %e, "Failed to ensure 'memory' collection in Qdrant");
            None
        } else {
            info!("✅ Qdrant 'memory' collection ready");
            Some(std::sync::Arc::new(QdrantStore::new(client)) as std::sync::Arc<dyn common::vector_store::VectorStore>)
        }
    };

    // --- Step 1.7: Start Axum HTTP server ---
    let http_port = settings.port;
    let pool_state = pool.clone();
    let app_state = AppState::new(pool_state.clone(), vector_store.clone());
    tokio::spawn(async move {
        let router = http::build_http_routes();
        let app = router.with_state(app_state);
        let addr = std::net::SocketAddr::from(([0, 0, 0, 0], http_port));
        axum::serve(tokio::net::TcpListener::bind(addr).await.unwrap(), app)
            .await
            .unwrap();
    });

    // --- Step 2: Setup local data directory ---
    let data_dir = PathBuf::from("data/memory");
    if !data_dir.exists() {
        fs::create_dir_all(&data_dir)?;
        info!("📁 Created memory data directory: {:?}", data_dir);
    }

    let file_path = data_dir.join("events.json");
    if !file_path.exists() {
        fs::write(&file_path, "[]")?;
        info!("📝 Initialized empty memory log file");
    }

    // --- Step 3: Start Bus Controller with Redis transport ---
    let redis_url = std::env::var("REDIS_URL").unwrap_or_else(|_| "redis://localhost:6379".to_string());
    let bus = BusController::start_with_redis(
        BusConfig {
            inbound_capacity: 1024,
            subscriber_capacity: 256,
            send_timeout_ms: 500,
        },
        Some(redis_url),
        Some("memory".to_string()),
        Some("thinkr:bus:workflow".to_string()),  // Use workflow channel
    )
    .await?;
    info!("✅ BusController started for Memory Service with Redis transport");

    // --- Step 4: Register message handlers ---
    {
        let file_path = file_path.clone();
        let controller = bus.clone();
        let pool = pool.clone();
        let vector_store_clone = vector_store.clone();
        controller
            .spawn_handler("memory-service", move |msg_arc| {
                let file_path = file_path.clone();
                let pool = pool.clone();
                let vector_store = vector_store_clone.clone();
                async move {
                    // Deserialize message type + payload for storage
                    let (event_type, payload) = match &*msg_arc {
                        BusMessage::GoalSubmitted { goal_id, payload } => (
                            "GoalSubmitted".to_string(),
                            json!({ "goal_id": goal_id, "payload": payload }),
                        ),
                        BusMessage::GoalUpdate { goal_id, payload } => (
                            "GoalUpdate".to_string(),
                            json!({ "goal_id": goal_id, "payload": payload }),
                        ),
                        BusMessage::ExecutionResult { result } => (
                            "ExecutionResult".to_string(),
                            json!({ "result": result }),
                        ),
                        BusMessage::CognitiveEvent { event } => (
                            "CognitiveEvent".to_string(),
                            json!({ "event": event }),
                        ),
                        BusMessage::Control { command, metadata } => (
                            "Control".to_string(),
                            json!({ "command": command, "metadata": metadata }),
                        ),
                    };

                    // Try DB insert if pool is available
                    let event_id = if let Some(pool) = &pool {
                        match sqlx::query(
                            "INSERT INTO memory_events (event_type, payload) VALUES ($1, $2) RETURNING id",
                        )
                        .bind(&event_type)
                        .bind(serde_json::to_value(&payload).unwrap())
                        .fetch_one(pool)
                        .await
                        {
                            Ok(row) => {
                                let id: sqlx::types::Uuid = row.try_get("id").unwrap();
                                Some(id)
                            }
                            Err(e) => {
                                error!(error = %e, "Failed to insert memory event into Postgres");
                                None
                            }
                        }
                    } else {
                        None
                    };

                    // Generate embedding and upsert to vector store if available
                    if let Some(vec_store) = &vector_store {
                        if let Some(id) = event_id {
                            let text = serde_json::to_string(&payload).unwrap();
                            let embedding = generate_embedding(&text);
                            info!(event_id = %id, "Upserting vector to Qdrant");
                            match vec_store.upsert("memory", &id.to_string(), &embedding, &payload).await {
                                Ok(_) => info!(event_id = %id, "✅ Vector upserted to Qdrant successfully"),
                                Err(e) => error!(error = %e, event_id = %id, "Failed to upsert embedding"),
                            }
                        } else {
                            info!("Skipping vector upsert: event_id is None (Postgres insert may have failed)");
                        }
                    } else {
                        info!("Skipping vector upsert: vector_store is None (Qdrant not configured)");
                    }

                    // Fallback to file if no DB
                    if pool.is_none() {
                        // Append to file fallback
                        let serialized = json!({
                            "timestamp": chrono::Utc::now().to_rfc3339(),
                            "type": event_type,
                            "payload": payload
                        });

                        if let Err(e) = append_json_line(&file_path, &serialized).await {
                            error!(error = %e, "Failed to append message to memory file");
                        }
                    }
                }
            })
            .await;
    }

    info!("✅ Memory handler registered");

    // --- Step 5: Publish startup event ---
    let startup_evt = json!({
        "message": "Memory service online",
        "service": "memory",
    });
    bus.publish(BusMessage::CognitiveEvent { event: startup_evt })
        .await?;

    info!("🟢 Memory Service running — press Ctrl+C to stop.");

    // --- Step 6: Shutdown Signal Handling (Heartbeat disabled) ---
    // HEARTBEAT DISABLED TO PREVENT MESSAGE OVERLOAD
    tokio::signal::ctrl_c().await.expect("Failed to wait for Ctrl+C");
    info!("🛑 Ctrl+C received — shutting down Memory Service");
    
    // Old heartbeat loop (disabled):
    // loop {
    //     tokio::select! {
    //         _ = tokio::signal::ctrl_c() => {
    //             info!("🛑 Ctrl+C received — shutting down Memory Service");
    //             break;
    //         }
    //         _ = sleep(Duration::from_secs(60)) => { // Reduced frequency
    //             let evt = json!({
    //                 "message": "Memory heartbeat",
    //                 "service": "memory",
    //                 "timestamp": chrono::Utc::now().to_rfc3339()
    //             });
    //             let _ = bus.publish(BusMessage::CognitiveEvent { event: evt }).await;
    //         }
    //     }
    // }

    // --- Step 7: Shutdown ---
    bus.shutdown().await;
    info!("✔ Memory Service stopped cleanly");
    Ok(())
}

/// Append a single JSON entry to a JSON array file.
/// This reads, appends, and overwrites the file.
async fn append_json_line(path: &PathBuf, entry: &serde_json::Value) -> Result<()> {
    // Read file contents
    let content = fs::read_to_string(&path)?;
    let mut arr: Vec<serde_json::Value> = serde_json::from_str(&content).unwrap_or_default();

    // Append new entry
    arr.push(entry.clone());

    // Rewrite
    let mut file = OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(&path)
        .await?;

    let updated = serde_json::to_string_pretty(&arr)?;
    file.write_all(updated.as_bytes()).await?;
    file.flush().await?;

    Ok(())
}
