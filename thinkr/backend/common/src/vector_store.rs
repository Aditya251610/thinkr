use anyhow::Result;
use async_trait::async_trait;

/// Minimal VectorStore trait used by memory-service for upsert and search.
#[async_trait]
pub trait VectorStore: Send + Sync + 'static {
    async fn upsert(&self, collection: &str, id: &str, vector: &[f64], payload: &serde_json::Value) -> Result<()>;
    async fn search(&self, collection: &str, vector: &[f64], top_k: usize) -> Result<serde_json::Value>;
}

use crate::qdrant::QdrantClient;

/// QdrantStore adapter that implements VectorStore using QdrantClient.
pub struct QdrantStore {
    client: QdrantClient,
}

impl QdrantStore {
    pub fn new(client: QdrantClient) -> Self {
        Self { client }
    }
}

#[async_trait]
impl VectorStore for QdrantStore {
    async fn upsert(&self, collection: &str, id: &str, vector: &[f64], payload: &serde_json::Value) -> Result<()> {
        self.client.upsert_point(collection, id, vector, payload).await?;
        Ok(())
    }

    async fn search(&self, collection: &str, vector: &[f64], top_k: usize) -> Result<serde_json::Value> {
        let res = self.client.search(collection, vector, top_k, None).await?;
        Ok(res)
    }
}
