Embeddings and vector storage

This repository includes a minimal embeddings storage implementation using Postgres arrays (double precision[]). It's intended as a simple, portable option for small-scale similarity search. For production workloads you may want to replace this with `pgvector` or an external vector engine (Qdrant, Pinecone, Milvus).

Migration

- `deployment/migrations/010_add_embeddings_table.sql` creates the `embeddings` table.

Usage (Rust)

- `common::vector::PgVectorStore` provides:
  - `upsert_embedding(item_type, item_id, embedding, metadata)`
  - `search_similar(embedding, top_k)` — naive linear scan; not suitable for large datasets.

Example: create a `PgPool` and then `let store = PgVectorStore::new(pool);`

Notes

- This implementation stores vectors as `double precision[]` and performs similarity in Rust (cosine similarity). It's simple but not efficient for large data sets.
- Consider integrating `pgvector` or an external kNN service for production-scale search.
