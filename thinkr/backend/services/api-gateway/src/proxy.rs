use std::sync::Arc;
use axum::{
    extract::{Path, State},
    http::{HeaderMap, Request, Response, StatusCode},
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
        "monitor" => cfg.monitor_url.clone(),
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
    let target = format!("{}/{}", base.trim_end_matches('/'), path.trim_start_matches('/'));

    // Build reqwest request
    let mut builder = client.request(method, &target);

    // Copy headers except host
    for (name, value) in headers.iter() {
        if name == "host" {
            continue;
        }
        builder = builder.header(name, value);
    }

    // Send
    let response = builder
        .body(body_bytes)
        .send()
        .await
        .map_err(|e| {
            tracing::error!("proxy execute error: {:?}", e);
            StatusCode::BAD_GATEWAY
        })?;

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
