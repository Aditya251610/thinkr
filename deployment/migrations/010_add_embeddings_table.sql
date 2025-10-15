-- 010_add_embeddings_table.sql
-- Simple embeddings table using Postgres double precision[] for storing vectors.
-- This is a minimal, portable approach (avoids pgvector dependency). For production
-- consider pgvector/Qdrant for indexing and large-scale kNN search.

CREATE TABLE IF NOT EXISTS embeddings (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  item_type text NOT NULL,
  item_id text NOT NULL,
  embedding double precision[] NOT NULL,
  metadata jsonb,
  created_at timestamptz DEFAULT now(),
  updated_at timestamptz DEFAULT now(),
  UNIQUE (item_type, item_id)
);

CREATE INDEX IF NOT EXISTS idx_embeddings_item ON embeddings (item_type, item_id);

-- Note: this storage format is simple but does not provide efficient vector indices.
-- For production-scale similarity search, use pgvector extension or an external
-- vector engine like Qdrant, Pinecone, or Milvus.
