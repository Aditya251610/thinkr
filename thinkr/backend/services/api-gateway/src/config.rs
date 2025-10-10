use anyhow::Result;
use std::env;

#[derive(Debug, Clone)]
pub struct Settings {
    pub auth_service_url: String,
    pub port: u16,
    // internal service URLs: environment-driven
    pub monitor_url: String,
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
        let monitor_url = env::var("SERVICE_MONITOR_URL").unwrap_or_else(|_| "http://127.0.0.1:4100".to_string());
        let kernel_url = env::var("SERVICE_KERNEL_URL").unwrap_or_else(|_| "http://127.0.0.1:4200".to_string());
        let planner_url = env::var("SERVICE_PLANNER_URL").unwrap_or_else(|_| "http://127.0.0.1:4300".to_string());
        let reasoner_url = env::var("SERVICE_REASONER_URL").unwrap_or_else(|_| "http://127.0.0.1:4400".to_string());
        let executor_url = env::var("SERVICE_EXECUTOR_URL").unwrap_or_else(|_| "http://127.0.0.1:4500".to_string());

        Ok(Self {
            auth_service_url,
            port,
            monitor_url,
            kernel_url,
            planner_url,
            reasoner_url,
            executor_url,
        })
    }
}
