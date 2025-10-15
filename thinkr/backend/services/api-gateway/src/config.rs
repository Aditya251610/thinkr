use anyhow::Result;
use std::env;

#[derive(Debug, Clone)]
pub struct Settings {
    pub auth_service_url: String,
    pub port: u16,
    // feature toggles
    pub rate_limit_enabled: bool,
    pub rate_limit_per_minute: u64,
    pub retry_enabled: bool,
    pub retry_max_attempts: u8,
    pub retry_base_backoff_ms: u64,
    pub tracing_enabled: bool,
    // Distributed rate limit (Redis)
    pub redis_url: Option<String>,
    pub redis_rate_limit_enabled: bool,
    // OpenTelemetry / metrics
    pub otel_enabled: bool,
    pub otel_endpoint: Option<String>,
    // internal service URLs: environment-driven
    pub monitor_url: String,
    pub memory_url: String,
    pub agent_url: String,
    pub kernel_url: String,
    pub planner_url: String,
    pub reasoner_url: String,
    pub executor_url: String,
}

impl Settings {
    pub fn from_env() -> Result<Self> {
        let auth_service_url = env::var("AUTH_SERVICE_URL")
            .unwrap_or_else(|_| "http://127.0.0.1:4000".to_string());
        let port = env::var("PORT").ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(8080u16);
        let rate_limit_enabled = env::var("GATEWAY_RATE_LIMIT_ENABLED").ok().map(|v| v != "0").unwrap_or(true);
        let rate_limit_per_minute = env::var("GATEWAY_RATE_LIMIT_PER_MINUTE").ok().and_then(|s| s.parse().ok()).unwrap_or(600u64);
        let retry_enabled = env::var("GATEWAY_RETRY_ENABLED").ok().map(|v| v != "0").unwrap_or(true);
        let retry_max_attempts = env::var("GATEWAY_RETRY_MAX_ATTEMPTS").ok().and_then(|s| s.parse().ok()).unwrap_or(3u8);
        let retry_base_backoff_ms = env::var("GATEWAY_RETRY_BASE_BACKOFF_MS").ok().and_then(|s| s.parse().ok()).unwrap_or(50u64);
        let tracing_enabled = env::var("GATEWAY_TRACING_ENABLED").ok().map(|v| v != "0").unwrap_or(true);
    let redis_url = env::var("REDIS_URL").ok();
    let redis_rate_limit_enabled = env::var("GATEWAY_REDIS_RATE_LIMIT_ENABLED").ok().map(|v| v != "0").unwrap_or(false);
    let otel_enabled = env::var("GATEWAY_OTEL_ENABLED").ok().map(|v| v != "0").unwrap_or(false);
    let otel_endpoint = env::var("GATEWAY_OTEL_ENDPOINT").ok();
    let monitor_url = env::var("SERVICE_MONITOR_URL").unwrap_or_else(|_| "http://127.0.0.1:4100".to_string());
    let memory_url = env::var("SERVICE_MEMORY_URL").unwrap_or_else(|_| "http://127.0.0.1:4700".to_string());
    let agent_url = env::var("SERVICE_AGENT_URL").unwrap_or_else(|_| "http://127.0.0.1:4500".to_string());
    let kernel_url = env::var("SERVICE_KERNEL_URL").unwrap_or_else(|_| "http://127.0.0.1:4200".to_string());
        let planner_url = env::var("SERVICE_PLANNER_URL").unwrap_or_else(|_| "http://127.0.0.1:4300".to_string());
        let reasoner_url = env::var("SERVICE_REASONER_URL").unwrap_or_else(|_| "http://127.0.0.1:4400".to_string());
        let executor_url = env::var("SERVICE_EXECUTOR_URL").unwrap_or_else(|_| "http://127.0.0.1:4500".to_string());

        Ok(Self {
            auth_service_url,
            port,
            monitor_url,
            memory_url,
            agent_url,
            kernel_url,
            planner_url,
            reasoner_url,
            executor_url,
            rate_limit_enabled,
            rate_limit_per_minute,
            retry_enabled,
            retry_max_attempts,
            retry_base_backoff_ms,
            tracing_enabled,
            redis_url,
            redis_rate_limit_enabled,
            otel_enabled,
            otel_endpoint,
        })
    }
}
