-- 003_create_executions.sql
-- Creates the executions table used by executor-service to persist task results

CREATE TABLE IF NOT EXISTS executions (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  goal_id TEXT NOT NULL,
  task TEXT NOT NULL,
  status TEXT NOT NULL,
  duration_ms INT,
  output JSONB,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_executions_goal_id ON executions (goal_id);
