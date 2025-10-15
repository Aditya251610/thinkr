-- 002_create_memory_events.sql
-- Creates memory_events table used by memory-service

CREATE EXTENSION IF NOT EXISTS pgcrypto;

CREATE TABLE IF NOT EXISTS memory_events (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    event_type TEXT NOT NULL,
    payload JSONB NOT NULL
);

-- Optional index to accelerate recent reads
CREATE INDEX IF NOT EXISTS idx_memory_events_created_at ON memory_events (created_at DESC);
