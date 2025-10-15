use axum::{Router, routing::get, Json};
use tower_http::cors::CorsLayer;
use std::sync::Arc;
use tokio::sync::Mutex;
use crate::ReasonerStats;

pub fn build_http_routes(stats: Arc<Mutex<ReasonerStats>>) -> Router {
    Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/metrics", get({
            let stats = stats.clone();
            move || async move {
                let s = stats.lock().await;
                Json(s.summary())
            }
        }))
        .layer(CorsLayer::permissive())
}
