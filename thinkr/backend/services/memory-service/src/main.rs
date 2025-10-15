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
use sqlx::PgPool;

use common::config::Settings;
use common::utils::logger;
use common::qdrant::QdrantClient;
use common::vector_store::QdrantStore;
use neuralbus::{BusConfig, BusController, BusMessage};
mod http;
mod state;
use state::AppState;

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
            match PgPool::connect(&database_url).await {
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

        // --- Step 1.5: Start Axum HTTP server ---
        let http_port = settings.port;
        // Prepare optional Qdrant vector store
        let qdrant_url = std::env::var("QDRANT_URL").unwrap_or_default();
        let qdrant_key = std::env::var("QDRANT_API_KEY").ok();
        let vector_store = if qdrant_url.is_empty() {
            None
        } else {
            let client = if let Some(k) = qdrant_key.as_deref() { QdrantClient::with_key(&qdrant_url, Some(k)) } else { QdrantClient::new(&qdrant_url) };
            Some(std::sync::Arc::new(QdrantStore::new(client)) as std::sync::Arc<dyn common::vector_store::VectorStore>)
        };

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

    // --- Step 2.5: Connect to Postgres (optional) ---
    dotenv().ok();
    let database_url = std::env::var("DATABASE_URL").unwrap_or_default();
    let pool = if database_url.is_empty() {
        info!("No DATABASE_URL provided, running with file-only persistence");
        None
    } else {
        match PgPool::connect(&database_url).await {
            Ok(p) => {
                info!("Connected to Postgres at {}", database_url);
                // Ensure table exists
                if let Err(e) = sqlx::query(r#"
                    CREATE TABLE IF NOT EXISTS memory_events (
                        id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
                        created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
                        event_type TEXT NOT NULL,
                        payload JSONB NOT NULL
                    )
                "#).execute(&p).await {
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

    // --- Step 3: Start Bus Controller ---
    let bus = BusController::start(BusConfig {
        inbound_capacity: 1024,
        subscriber_capacity: 256,
        send_timeout_ms: 500,
    })
    .await?;
    info!("✅ BusController started for Memory Service");

    // --- Step 4: Register message handlers ---
    {
        let file_path = file_path.clone();
        let controller = bus.clone();
        let pool = pool.clone();
        controller
            .spawn_handler("memory-service", move |msg_arc| {
                let file_path = file_path.clone();
                let pool = pool.clone();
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
                    if let Some(pool) = &pool {
                        if let Err(e) = sqlx::query(
                            "INSERT INTO memory_events (event_type, payload) VALUES ($1, $2)",
                        )
                        .bind(&event_type)
                        .bind(serde_json::to_value(&payload).unwrap())
                        .execute(pool)
                        .await
                        {
                            error!(error = %e, "Failed to insert memory event into Postgres");
                        }
                    } else {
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

    // --- Step 6: Heartbeat Loop ---
    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                info!("🛑 Ctrl+C received — shutting down Memory Service");
                break;
            }
            _ = sleep(Duration::from_secs(15)) => {
                let evt = json!({
                    "message": "Memory heartbeat",
                    "service": "memory",
                    "timestamp": chrono::Utc::now().to_rfc3339()
                });
                let _ = bus.publish(BusMessage::CognitiveEvent { event: evt }).await;
            }
        }
    }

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
