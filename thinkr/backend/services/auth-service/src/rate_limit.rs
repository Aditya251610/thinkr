use dashmap::DashMap;
use std::time::{Duration, Instant};
use once_cell::sync::Lazy;

#[derive(Debug)]
struct Limit {
    count: u64,
    last_reset: Instant,
}

static RATE_LIMITS: Lazy<DashMap<String, Limit>> = Lazy::new(DashMap::new);
const WINDOW: Duration = Duration::from_secs(60); // 1-minute window
const MAX_REQS: u64 = 60; // default per-minute limit

pub fn check_rate_limit(api_key: &str) -> bool {
    let mut entry = RATE_LIMITS.entry(api_key.to_string()).or_insert_with(|| Limit {
        count: 0,
        last_reset: Instant::now(),
    });

    if entry.last_reset.elapsed() > WINDOW {
        entry.count = 0;
        entry.last_reset = Instant::now();
    }

    if entry.count >= MAX_REQS {
        false
    } else {
        entry.count += 1;
        true
    }
}
