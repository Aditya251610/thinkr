use axum::{Router, routing::get, Json, extract::State};
use serde_json::json;
use chrono::{DateTime, Utc};
use parking_lot::Mutex;
use std::{collections::HashMap, sync::Arc};

use crate::ServiceMap;

pub fn build_http_routes(service_state: ServiceMap) -> Router {
    Router::new()
        .route("/health", get({
            let state = service_state.clone();
            move || async move {
                let health = get_overall_health(&state).await;
                Json(health)
            }
        }))
        .route("/metrics", get({
            let state = service_state.clone();
            move || async move {
                let metrics = get_service_metrics(&state).await;
                Json(metrics)
            }
        }))
        .layer(tower_http::cors::CorsLayer::permissive())
        .with_state(())
}

async fn get_overall_health(service_state: &ServiceMap) -> serde_json::Value {
    let now = Utc::now();
    let timeout_secs = 60; // configurable?
    let expected_services = vec!["kernel", "planner", "executor", "reasoner", "memory", "monitor", "auth"];

    let map = service_state.lock();
    let mut healthy = true;
    let mut services = serde_json::Map::new();

    for svc in expected_services {
        let last_seen = map.get(svc);
        let is_online = last_seen.map(|dt| (now - *dt).num_seconds() < timeout_secs).unwrap_or(false);
        services.insert(svc.to_string(), json!({
            "online": is_online,
            "last_seen": last_seen.map(|dt| dt.to_rfc3339()).unwrap_or("never".to_string())
        }));
        if !is_online {
            healthy = false;
        }
    }

    json!({
        "overall_healthy": healthy,
        "services": services
    })
}

async fn get_service_metrics(service_state: &ServiceMap) -> serde_json::Value {
    let now = Utc::now();
    let map = service_state.lock();
    let mut metrics = serde_json::Map::new();

    for (svc, last_seen) in map.iter() {
        let uptime_secs = (now - *last_seen).num_seconds();
        metrics.insert(svc.clone(), json!({
            "last_seen": last_seen.to_rfc3339(),
            "seconds_since_last_heartbeat": uptime_secs
        }));
    }

    json!({
        "service_metrics": metrics
    })
}
