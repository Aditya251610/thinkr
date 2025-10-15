use anyhow::Result;
use sqlx::PgPool;
use sqlx::Row;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbeddingRecord {
    pub id: Uuid,
    pub item_type: String,
    pub item_id: String,
    pub embedding: Vec<f64>,
    pub metadata: serde_json::Value,
}

pub struct PgVectorStore {
    pool: PgPool,
}

impl PgVectorStore {
    pub fn new(pool: PgPool) -> Self { Self { pool } }

    pub async fn upsert_embedding(&self, item_type: &str, item_id: &str, embedding: &[f64], metadata: &serde_json::Value) -> Result<()> {
        // store embedding as double precision[]
        let emb_array: Vec<f64> = embedding.to_vec();
        sqlx::query(r#"
            INSERT INTO embeddings (item_type, item_id, embedding, metadata)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (item_type, item_id) DO UPDATE SET embedding = EXCLUDED.embedding, metadata = EXCLUDED.metadata, updated_at = now()
        "#)
        .bind(item_type)
        .bind(item_id)
        .bind(emb_array)
        .bind(metadata)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Naive linear search: fetch all embeddings and compute cosine similarity in Rust.
    /// Not suitable for large datasets; intended as a simple builtin.
    pub async fn search_similar(&self, embedding: &[f64], top_k: usize) -> Result<Vec<(EmbeddingRecord, f64)>> {
        let rows = sqlx::query("SELECT id, item_type, item_id, embedding, metadata FROM embeddings")
            .fetch_all(&self.pool)
            .await?;

        let mut results = Vec::new();
        for r in rows {
            // Safely extract columns by name; skip row on any extraction error
            let emb_res: Result<Vec<f64>, _> = r.try_get("embedding");
            let emb = match emb_res {
                Ok(v) => v,
                Err(_) => continue,
            };
            if emb.len() != embedding.len() { continue; }

            let id: Uuid = match r.try_get("id") {
                Ok(v) => v,
                Err(_) => continue,
            };
            let item_type: String = match r.try_get("item_type") {
                Ok(v) => v,
                Err(_) => continue,
            };
            let item_id: String = match r.try_get("item_id") {
                Ok(v) => v,
                Err(_) => continue,
            };
            let metadata: serde_json::Value = r.try_get("metadata").unwrap_or(serde_json::json!({}));

            let score = cosine_similarity(embedding, &emb);
            results.push((EmbeddingRecord {
                id,
                item_type,
                item_id,
                embedding: emb,
                metadata,
            }, score));
        }
        results.sort_by(|a,b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        results.truncate(top_k);
        Ok(results)
    }
}

fn cosine_similarity(a: &[f64], b: &[f64]) -> f64 {
    let dot: f64 = a.iter().zip(b.iter()).map(|(x,y)| x*y).sum();
    let an: f64 = a.iter().map(|x| x*x).sum::<f64>().sqrt();
    let bn: f64 = b.iter().map(|x| x*x).sum::<f64>().sqrt();
    if an == 0.0 || bn == 0.0 { 0.0 } else { dot / (an*bn) }
}
