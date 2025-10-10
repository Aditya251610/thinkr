use std::{net::SocketAddr, sync::Arc, time::Duration};

use axum::{
    body::Body,
    extract::State,
    http::{HeaderMap, Request, StatusCode, Uri},
    middleware::{self, Next},
    response::IntoResponse,
    routing::{any, get},
    Router,
};
use dotenvy::dotenv;
use tower_http::{cors::CorsLayer, trace::TraceLayer};
use tracing::info;

mod auth_client;
mod proxy;
mod rate_limit;
mod config;

use auth_client::AuthClient;
use config::Settings;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let settings = Settings::from_env()?;
    info!(?settings, "starting api-gateway");

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()?;

    let auth = Arc::new(AuthClient::new(client.clone(), settings.auth_service_url.clone()));
    let cfg = Arc::new(settings);

    // Routes
    let app = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/metrics", get(metrics_handler))
        .route("/ping", get(|| async { "pong" }))
        .route("/svc/:service/*path", any(proxy::service_proxy))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        // Auth middleware only for /svc routes
        .route_layer(middleware::from_fn({
            let auth = auth.clone();
            let cfg = cfg.clone();
            move |req, next| auth_middleware(req, next, auth.clone(), cfg.clone())
        }))
        .with_state(AppState { auth, cfg: cfg.clone() });

    let addr = SocketAddr::from(([0, 0, 0, 0], cfg.port));
    info!("🚀 API Gateway listening on http://{}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

async fn metrics_handler() -> impl IntoResponse {
    (StatusCode::OK, "gateway_uptime_seconds 1\n")
}

#[derive(Clone)]
pub struct AppState {
    pub auth: Arc<AuthClient>,
    pub cfg: Arc<Settings>,
}

async fn auth_middleware(
    mut req: Request<Body>,
    next: Next,
    auth: Arc<AuthClient>,
    _cfg: Arc<Settings>,
) -> impl IntoResponse {
    // Only protect /svc routes
    let path = req.uri().path().to_string();
    if !path.starts_with("/svc/") {
        return next.run(req).await;
    }

    // Extract API key
    let key_opt = extract_api_key(req.headers(), req.uri());
    let api_key = match key_opt {
        Some(k) => k,
        None => return (StatusCode::UNAUTHORIZED, "missing api key").into_response(),
    };

    // Local rate limiting
    if !rate_limit::check_rate_limit(&api_key) {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limit exceeded").into_response();
    }

    // Validate with auth service
    match auth.validate_key(&api_key).await {
        Ok(true) => {
            req.headers_mut().insert(
                "x-forwarded-api-key-prefix",
                auth::prefix_header_value(&api_key)
                    .unwrap_or_else(|| axum::http::HeaderValue::from_static("")),
            );

            next.run(req).await
        }
        Ok(false) => (StatusCode::UNAUTHORIZED, "invalid api key").into_response(),
        Err(e) => {
            tracing::error!("auth.validate error: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, "auth service error").into_response()
        }
    }
}

// Extract key from header or query
fn extract_api_key(headers: &HeaderMap, uri: &Uri) -> Option<String> {
    if let Some(v) = headers.get("authorization") {
        if let Ok(s) = v.to_str() {
            if s.to_lowercase().starts_with("bearer ") {
                return Some(s[7..].trim().to_string());
            }
        }
    }
    if let Some(v) = headers.get("x-api-key") {
        if let Ok(s) = v.to_str() {
            return Some(s.to_string());
        }
    }
    if let Some(query) = uri.query() {
        for pair in query.split('&') {
            let mut kv = pair.splitn(2, '=');
            if let (Some(k), Some(v)) = (kv.next(), kv.next()) {
                if k == "api_key" {
                    return Some(urlencoding::decode(v).ok()?.to_string());
                }
            }
        }
    }
    None
}

mod auth {
    use base64::{engine::general_purpose, Engine as _};
    use sha2::{Digest, Sha256};
    use axum::http::HeaderValue;

    pub fn prefix_header_value(api_key: &str) -> Option<HeaderValue> {
        let prefix = api_key.get(..16).unwrap_or(api_key);
        HeaderValue::from_str(prefix).ok()
    }

    #[allow(dead_code)]
    pub fn hash_api_key(api_key: &str) -> String {
        let mut hasher = Sha256::new();
        hasher.update(api_key);
        general_purpose::STANDARD.encode(hasher.finalize())
    }
}
