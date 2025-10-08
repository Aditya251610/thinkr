use tracing_subscriber::{fmt, EnvFilter};
use std::env;

/// Initialize the global tracing logger.
///
/// Automatically detects the environment (dev/test/prod)
/// and sets the log format + filter accordingly.
pub fn init_logger() {
    // Get log level from env, fallback to INFO
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info"));

    // Detect environment mode (for formatting)
    let env = env::var("APP_ENV").unwrap_or_else(|_| "development".into());

    // For development, show pretty logs. For production, use JSON logs.
    if env == "development" {
        fmt()
            .with_env_filter(filter)
            .with_target(false)
            .pretty()
            .init();
    } else {
        fmt()
            .with_env_filter(filter)
            .json()
            .flatten_event(true)
            .with_current_span(true)
            .with_span_list(true)
            .init();
    }

    tracing::info!("Logger initialized (env: {})", env);
}
