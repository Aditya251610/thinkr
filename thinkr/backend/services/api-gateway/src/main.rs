use std::{net::SocketAddr, sync::Arc, time::Duration};

use axum::{
    body::Body,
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
mod redis_token_bucket;
use redis_token_bucket::RedisTokenBucket;
use prometheus::{Encoder, TextEncoder, Registry, IntCounter};
mod telemetry;
mod config;

use auth_client::AuthClient;
use config::Settings;
use neuralbus::{BusConfig, BusController, BusMessage};
use serde_json::json;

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

    // Initialize telemetry if enabled
    if cfg.otel_enabled {
        if let Err(e) = telemetry::init_otel(cfg.otel_endpoint.clone()).await {
            tracing::warn!("otel init failed: {:?}", e);
        } else {
            tracing::info!("otel initialized");
        }
    }

    // Start optional BusController for API Gateway (publish startup event)
    if std::env::var("DISABLE_BUS").unwrap_or_default() != "1" {
        if let Ok(controller) = BusController::start(BusConfig::default()).await {
            let _ = controller.spawn_handler("api-gateway", move |_msg| async move {
                // Gateway may receive Control messages in future
            }).await;
            let _ = controller.publish(BusMessage::CognitiveEvent { event: json!({"service":"api-gateway","message":"gateway started"}) }).await;
        }
    }

    // Routes
    // Prepare redis token-bucket limiter if configured
    let redis_limiter = if cfg.redis_rate_limit_enabled {
        if let Some(redis_url) = &cfg.redis_url {
            match RedisTokenBucket::new(redis_url).await {
                Ok(r) => Some(Arc::new(r)),
                Err(e) => {
                    tracing::error!("failed to connect to redis for rate limiting: {:?}", e);
                    None
                }
            }
        } else {
            tracing::warn!("redis_rate_limit_enabled=true but REDIS_URL not set");
            None
        }
    } else { None };

    // Build AppState to pass to handlers and middleware
    let app_state = AppState { auth: auth.clone(), cfg: cfg.clone(), redis_limiter };

    // Prometheus registry and counters
    let registry = Registry::new();
    let requests_counter = IntCounter::new("gateway_requests_total", "Total proxied requests").unwrap();
    let rate_limited_counter = IntCounter::new("gateway_rate_limited_total", "Total rate-limited requests").unwrap();
    registry.register(Box::new(requests_counter.clone())).ok();
    registry.register(Box::new(rate_limited_counter.clone())).ok();

    let app = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/metrics", get({
            let registry = registry.clone();
            move || {
                let encoder = TextEncoder::new();
                let metric_families = registry.gather();
                let mut buffer = Vec::new();
                encoder.encode(&metric_families, &mut buffer).unwrap();
                async move { (StatusCode::OK, String::from_utf8(buffer).unwrap()) }
            }
        }))
        .route("/ping", get(|| async { "pong" }))
        .route("/svc/:service/*path", any(proxy::service_proxy))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        // Auth middleware only for /svc routes
        .route_layer(middleware::from_fn({
            let auth = auth.clone();
            let cfg = cfg.clone();
            let app_state = app_state.clone();
            let requests_counter = requests_counter.clone();
            let rate_limited_counter = rate_limited_counter.clone();
            move |req, next| auth_middleware(req, next, auth.clone(), cfg.clone(), app_state.clone(), requests_counter.clone(), rate_limited_counter.clone())
        }))
        .with_state(app_state.clone());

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
    pub redis_limiter: Option<Arc<RedisTokenBucket>>,
}

async fn auth_middleware(
    mut req: Request<Body>,
    next: Next,
    auth: Arc<AuthClient>,
    _cfg: Arc<Settings>,
    state: AppState,
    requests_counter: IntCounter,
    rate_limited_counter: IntCounter,
) -> impl IntoResponse {
    // Only protect /svc routes
    let path = req.uri().path().to_string();
    if !path.starts_with("/svc/") {
        return next.run(req).await;
    }

    // EXCLUDE auth service endpoints from authentication (allow API key generation/validation/etc)
    if path.starts_with("/svc/auth/") {
        return next.run(req).await;
    }

    // Extract API key
    let key_opt = extract_api_key(req.headers(), req.uri());
    let api_key = match key_opt {
        Some(k) => k,
        None => return (StatusCode::UNAUTHORIZED, "missing api key").into_response(),
    };

    // Distributed or local rate limiting (configurable)
    if _cfg.rate_limit_enabled {
        // Prefer Redis-backed limiter when available
        if let Some(limiter) = &state.redis_limiter {
            match limiter.take(&api_key, (_cfg.rate_limit_per_minute as f64) / 60.0, _cfg.rate_limit_per_minute as f64).await {
                Ok(allowed) => if !allowed {
                    rate_limited_counter.inc();
                    return (StatusCode::TOO_MANY_REQUESTS, "rate limit exceeded").into_response();
                },
                Err(e) => tracing::warn!("redis limiter error: {:?}", e),
            }
        } else {
            if !rate_limit::check_rate_limit(&api_key, _cfg.rate_limit_per_minute) {
                rate_limited_counter.inc();
                return (StatusCode::TOO_MANY_REQUESTS, "rate limit exceeded").into_response();
            }
        }
    }

    // Validate with auth service
    match auth.validate_key(&api_key).await {
        Ok(true) => {
            req.headers_mut().insert(
                "x-forwarded-api-key-prefix",
                auth::prefix_header_value(&api_key)
                    .unwrap_or_else(|| axum::http::HeaderValue::from_static("")),
            );

            requests_counter.inc();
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
