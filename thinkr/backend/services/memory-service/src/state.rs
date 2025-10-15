use sqlx::PgPool;
use std::sync::Arc;
use common::vector_store::VectorStore;

#[derive(Clone)]
pub struct AppState {
    pub db: Option<PgPool>,
    pub vector: Option<Arc<dyn VectorStore>>,
}

impl AppState {
    pub fn new(db: Option<PgPool>, vector: Option<Arc<dyn VectorStore>>) -> Self {
        Self { db, vector }
    }
}
