use anyhow::Result;
use serde::Serialize;
use reqwest::{Client, header::{HeaderMap, HeaderValue}};

#[derive(Clone)]
pub struct QdrantClient {
    base: String,
    client: Client,
}

#[derive(Serialize)]
struct PointUpsert {
    id: String,
    vector: Vec<f64>,
    payload: serde_json::Value,
}

impl QdrantClient {
    pub fn new(base_url: &str) -> Self {
        QdrantClient::with_key(base_url, None::<&str>)
    }

    /// Create a client that will include `api-key: <key>` header on requests when provided.
    pub fn with_key(base_url: &str, api_key: Option<&str>) -> Self {
        let mut headers = HeaderMap::new();
        if let Some(k) = api_key {
            if let Ok(v) = HeaderValue::from_str(k) {
                headers.insert("api-key", v);
            }
        }
        let client = Client::builder().default_headers(headers).build().expect("failed to build reqwest client");
        QdrantClient { base: base_url.trim_end_matches('/').to_string(), client }
    }

    /// Ensure a collection exists with the given vector size
    pub async fn ensure_collection(&self, collection: &str, vector_size: usize) -> Result<()> {
        // Check if collection exists
        let check_url = format!("{}/collections/{}", self.base, collection);
        let check_res = self.client.get(&check_url).send().await;
        
        if check_res.is_err() || !check_res.unwrap().status().is_success() {
            // Create collection if it doesn't exist
            let create_url = format!("{}/collections/{}", self.base, collection);
            let body = serde_json::json!({
                "vectors": {
                    "size": vector_size,
                    "distance": "Cosine"
                }
            });
            self.client.put(&create_url).json(&body).send().await?;
        }
        Ok(())
    }

    pub async fn upsert_point(&self, collection: &str, id: &str, vector: &[f64], payload: &serde_json::Value) -> Result<()> {
        let url = format!("{}/collections/{}/points?wait=true", self.base, collection);
        let body = serde_json::json!({ "points": [{ "id": id, "vector": vector, "payload": payload }] });
        let res = self.client.put(&url).json(&body).send().await?;
        
        // Check response status and body
        if !res.status().is_success() {
            let status = res.status();
            let error_body = res.text().await.unwrap_or_else(|_| "Unable to read error response".to_string());
            return Err(anyhow::anyhow!("Qdrant upsert failed with status {}: {}", status, error_body));
        }
        
        Ok(())
    }

    pub async fn search(&self, collection: &str, vector: &[f64], top_k: usize, filter: Option<serde_json::Value>) -> Result<serde_json::Value> {
        let url = format!("{}/collections/{}/points/search", self.base, collection);
        let body = serde_json::json!({ "vector": vector, "limit": top_k, "with_payload": true, "filter": filter });
        let res = self.client.post(&url).json(&body).send().await?;
        let v = res.json().await?;
        Ok(v)
    }
}
