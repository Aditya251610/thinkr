-- 001_create_api_keys.sql
-- Creates pgcrypto extension and api_keys table used by auth-service

CREATE EXTENSION IF NOT EXISTS pgcrypto;

CREATE TABLE IF NOT EXISTS api_keys (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id TEXT NOT NULL,
    key_hash TEXT NOT NULL,
    key_prefix TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at TIMESTAMPTZ,
    request_limit BIGINT DEFAULT 1000,
    request_count BIGINT DEFAULT 0,
    active BOOLEAN DEFAULT TRUE
);

-- Index to speed up lookups by prefix when validating keys
CREATE INDEX IF NOT EXISTS idx_api_keys_prefix ON api_keys (key_prefix);
