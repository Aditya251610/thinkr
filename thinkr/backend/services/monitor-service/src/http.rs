use axum::{Router, routing::get};
use tower_http::cors::CorsLayer;

pub fn build_http_routes() -> Router {
    Router::new()
        .route("/health", get(|| async { "ok" }))
        .layer(CorsLayer::permissive())
}
