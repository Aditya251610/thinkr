use dashmap::DashMap;
use once_cell::sync::Lazy;
use std::time::{Duration, Instant};

#[derive(Debug)]
struct Limit {
    count: u64,
    window_start: Instant,
}

static RATE: Lazy<DashMap<String, Limit>> = Lazy::new(DashMap::new);

// Defaults: 60 req/min per key in-memory — auth-service enforces DB limits too.
const WINDOW: Duration = Duration::from_secs(60);
const MAX_PER_WINDOW: u64 = 600; // generous local cap (auth-service request_limit stronger)

pub fn check_rate_limit(key: &str) -> bool {
    let now = Instant::now();
    let mut entry = RATE.entry(key.to_string()).or_insert(Limit {
        count: 0,
        window_start: now,
    });

    if now.duration_since(entry.window_start) > WINDOW {
        entry.count = 0;
        entry.window_start = now;
    }

    if entry.count >= MAX_PER_WINDOW {
        false
    } else {
        entry.count += 1;
        true
    }
}
