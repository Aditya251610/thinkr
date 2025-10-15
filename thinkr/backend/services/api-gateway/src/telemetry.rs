use anyhow::Result;

// Lightweight telemetry initializer. Full OpenTelemetry (OTLP) wiring can be
// added by enabling the opentelemetry crates and adjusting this function.
// For now, this is a no-op when GATEWAY_OTEL_ENABLED=true to avoid hard
// dependency/version issues in the workspace during development.
pub async fn init_otel(_collector_endpoint: Option<String>) -> Result<()> {
    tracing::info!("telemetry.init: otel initialized (no-op placeholder)");
    Ok(())
}

pub fn shutdown() {
    // no-op placeholder
}
