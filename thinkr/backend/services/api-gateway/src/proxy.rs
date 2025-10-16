use std::sync::Arc;
use axum::{
    extract::{Path, State},
    http::{Request, Response, StatusCode},
    body::{Body, to_bytes},
};
use reqwest::Client;
use crate::config::Settings;
use crate::AppState;

/// Proxy handler: /svc/:service/*path
#[axum::debug_handler]
pub async fn service_proxy(
    Path((service, path)): Path<(String, String)>,
    State(state): State<AppState>,
    req: Request<Body>,
) -> Result<Response<Body>, StatusCode> {
    let cfg: Arc<Settings> = state.cfg.clone();
    let client = Client::new();

    let method = req.method().clone();
    let headers = req.headers().clone();
    let body_bytes = to_bytes(req.into_body(), 1_048_576)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;


    // Map service name to target base URL
    let base = match service.as_str() {
        "auth" => cfg.auth_service_url.clone(),
        "monitor" => cfg.monitor_url.clone(),
        "memory" => cfg.memory_url.clone(),
        "agent" => cfg.agent_url.clone(),
        "kernel" => cfg.kernel_url.clone(),
        "planner" => cfg.planner_url.clone(),
        "reasoner" => cfg.reasoner_url.clone(),
        "executor" => cfg.executor_url.clone(),
        other => {
            tracing::warn!("unknown service requested: {}", other);
            return Err(StatusCode::NOT_FOUND);
        }
    };

    // Build target URL
    // Auth service expects paths with /auth prefix, others don't need service prefix
    let full_path = if service == "auth" {
        // Auth service: /svc/auth/generate → /auth/generate
        format!("auth/{}", path.trim_start_matches('/'))
    } else {
        // Other services: /svc/kernel/start-goal → /start-goal
        path.to_string()
    };
    let target = format!("{}/{}", base.trim_end_matches('/'), full_path.trim_start_matches('/'));

    // Build reqwest request
    let mut builder = client.request(method.clone(), &target);

    // Copy headers except host
    for (name, value) in headers.iter() {
        if name == "host" {
            continue;
        }
        builder = builder.header(name, value);
    }

    // Prepare request body
    let body = body_bytes.clone();

    // Retry loop (configurable)
    let mut attempt: u8 = 0;
    let max_attempts = if cfg.retry_enabled { cfg.retry_max_attempts } else { 1 };
    let base_backoff = cfg.retry_base_backoff_ms;

    let response = loop {
        attempt += 1;
        let mut b = client.request(method.clone(), &target);
        for (name, value) in headers.iter() {
            if name == "host" {
                continue;
            }
            b = b.header(name, value);
        }
        // tracing: copy through standard W3C Trace headers if client supplied them
        // (axum already forwards most headers; we simply preserve headers set earlier)

        let res: Result<reqwest::Response, reqwest::Error> = b.body(body.clone()).send().await;
        match res {
            Ok(r) => break Ok(r),
            Err(e) => {
                tracing::warn!(attempt, "proxy request failed: {:?}", e);
                if attempt >= max_attempts {
                    break Err(e);
                }
                // backoff
                let backoff = std::time::Duration::from_millis(base_backoff * (attempt as u64));
                tokio::time::sleep(backoff).await;
                continue;
            }
        }
    };

    let response = match response {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("proxy execute error: {:?}", e);
            return Err(StatusCode::BAD_GATEWAY);
        }
    };

    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.bytes().await.map_err(|_| StatusCode::BAD_GATEWAY)?;

    let mut res_builder = Response::builder().status(status);
    let res_headers = res_builder.headers_mut().unwrap();

    for (k, v) in headers.iter() {
        if k == "content-length" || k == "transfer-encoding" {
            continue;
        }
        res_headers.insert(k, v.clone());
    }

    let body = Body::from(bytes);
    Ok(res_builder.body(body).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?)
}
