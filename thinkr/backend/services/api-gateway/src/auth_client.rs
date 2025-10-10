use std::sync::Arc;
use reqwest::Client;
use serde::{Deserialize, Serialize};

#[derive(Clone)]
pub struct AuthClient {
    client: Arc<Client>,
    validate_url: String,
}

#[derive(Serialize)]
struct ValidateRequest {
    api_key: String,
}

#[derive(Deserialize)]
struct ValidateResponse {
    valid: bool,
}

impl AuthClient {
    pub fn new(client: Client, auth_service_url: String) -> Self {
        let validate_url = format!("{}/auth/validate", auth_service_url.trim_end_matches('/'));
        Self {
            client: Arc::new(client),
            validate_url,
        }
    }

    /// returns Ok(true) if valid; Ok(false) if invalid; Err on network/parse errors
    pub async fn validate_key(&self, api_key: &str) -> Result<bool, anyhow::Error> {
        let req = ValidateRequest {
            api_key: api_key.to_string(),
        };

        let resp = self.client.post(&self.validate_url).json(&req).send().await?;
        let status = resp.status();

        if status.is_success() {
            let body: ValidateResponse = resp.json().await?;
            Ok(body.valid)
        } else {
            let text = resp.text().await.unwrap_or_default();
            Err(anyhow::anyhow!("auth validate error status={} body={}", status, text))
        }
    }
}
