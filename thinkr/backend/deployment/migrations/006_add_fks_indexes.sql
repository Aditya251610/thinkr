-- 006_add_fks_indexes.sql
-- Add foreign keys and additional indexes to support queries and referential integrity

-- Ensure pgcrypto is available for gen_random_uuid()
CREATE EXTENSION IF NOT EXISTS pgcrypto;

-- Add foreign key from tasks.goal_id -> goals.id
DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM information_schema.table_constraints tc
    JOIN information_schema.key_column_usage kcu ON tc.constraint_name = kcu.constraint_name
    WHERE tc.constraint_type = 'FOREIGN KEY'
      AND tc.table_name = 'tasks'
      AND kcu.column_name = 'goal_id'
  ) THEN
    ALTER TABLE tasks
      ADD CONSTRAINT fk_tasks_goal FOREIGN KEY (goal_id) REFERENCES goals(id) ON DELETE CASCADE;
  END IF;
END$$;

-- Add foreign key from executions.goal_id -> goals.id
DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM information_schema.table_constraints tc
    JOIN information_schema.key_column_usage kcu ON tc.constraint_name = kcu.constraint_name
    WHERE tc.constraint_type = 'FOREIGN KEY'
      AND tc.table_name = 'executions'
      AND kcu.column_name = 'goal_id'
  ) THEN
    ALTER TABLE executions
      ADD CONSTRAINT fk_executions_goal FOREIGN KEY (goal_id) REFERENCES goals(id) ON DELETE CASCADE;
  END IF;
END$$;

-- Add indexes to speed up time-based queries and status lookups
CREATE INDEX IF NOT EXISTS idx_tasks_created_at ON tasks (created_at DESC);
CREATE INDEX IF NOT EXISTS idx_executions_created_at ON executions (created_at DESC);
CREATE INDEX IF NOT EXISTS idx_executions_status ON executions (status);

-- Optional: index for queries selecting recent tasks by goal+status
CREATE INDEX IF NOT EXISTS idx_tasks_goal_status ON tasks (goal_id, status);
