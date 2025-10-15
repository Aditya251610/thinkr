-- 007_add_updated_at_and_defaults.sql
-- Add updated_at columns, sensible defaults for status columns, and a trigger to maintain updated_at

CREATE EXTENSION IF NOT EXISTS pgcrypto;

-- Add updated_at column to goals, tasks, executions, memory_events, api_keys if missing
DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM information_schema.columns
    WHERE table_name='goals' AND column_name='updated_at'
  ) THEN
    ALTER TABLE goals ADD COLUMN updated_at TIMESTAMPTZ DEFAULT now();
  END IF;

  IF NOT EXISTS (
    SELECT 1 FROM information_schema.columns
    WHERE table_name='tasks' AND column_name='updated_at'
  ) THEN
    ALTER TABLE tasks ADD COLUMN updated_at TIMESTAMPTZ DEFAULT now();
  END IF;

  IF NOT EXISTS (
    SELECT 1 FROM information_schema.columns
    WHERE table_name='executions' AND column_name='updated_at'
  ) THEN
    ALTER TABLE executions ADD COLUMN updated_at TIMESTAMPTZ DEFAULT now();
  END IF;

  IF NOT EXISTS (
    SELECT 1 FROM information_schema.columns
    WHERE table_name='memory_events' AND column_name='updated_at'
  ) THEN
    ALTER TABLE memory_events ADD COLUMN updated_at TIMESTAMPTZ DEFAULT now();
  END IF;

  IF NOT EXISTS (
    SELECT 1 FROM information_schema.columns
    WHERE table_name='api_keys' AND column_name='updated_at'
  ) THEN
    ALTER TABLE api_keys ADD COLUMN updated_at TIMESTAMPTZ DEFAULT now();
  END IF;
END$$;

-- Set sensible defaults for status columns (if no default exists)
DO $$
BEGIN
  -- tasks.status default to 'planned'
  IF NOT EXISTS (
    SELECT 1 FROM pg_attrdef ad
    JOIN pg_class c ON ad.adrelid = c.oid
    JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum = ad.adnum
    WHERE c.relname = 'tasks' AND a.attname = 'status'
  ) THEN
    ALTER TABLE tasks ALTER COLUMN status SET DEFAULT 'planned';
  END IF;

  -- executions.status default to 'pending'
  IF NOT EXISTS (
    SELECT 1 FROM pg_attrdef ad
    JOIN pg_class c ON ad.adrelid = c.oid
    JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum = ad.adnum
    WHERE c.relname = 'executions' AND a.attname = 'status'
  ) THEN
    ALTER TABLE executions ALTER COLUMN status SET DEFAULT 'pending';
  END IF;
END$$;

-- Create or replace trigger function to update updated_at on row update
CREATE OR REPLACE FUNCTION set_updated_at_column()
RETURNS TRIGGER AS $$
BEGIN
  NEW.updated_at = now();
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;

-- Attach trigger to tables
DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_trigger WHERE tgname = 'set_updated_at_goals'
  ) THEN
    CREATE TRIGGER set_updated_at_goals
    BEFORE UPDATE ON goals
    FOR EACH ROW
    EXECUTE PROCEDURE set_updated_at_column();
  END IF;

  IF NOT EXISTS (
    SELECT 1 FROM pg_trigger WHERE tgname = 'set_updated_at_tasks'
  ) THEN
    CREATE TRIGGER set_updated_at_tasks
    BEFORE UPDATE ON tasks
    FOR EACH ROW
    EXECUTE PROCEDURE set_updated_at_column();
  END IF;

  IF NOT EXISTS (
    SELECT 1 FROM pg_trigger WHERE tgname = 'set_updated_at_executions'
  ) THEN
    CREATE TRIGGER set_updated_at_executions
    BEFORE UPDATE ON executions
    FOR EACH ROW
    EXECUTE PROCEDURE set_updated_at_column();
  END IF;

  IF NOT EXISTS (
    SELECT 1 FROM pg_trigger WHERE tgname = 'set_updated_at_memory_events'
  ) THEN
    CREATE TRIGGER set_updated_at_memory_events
    BEFORE UPDATE ON memory_events
    FOR EACH ROW
    EXECUTE PROCEDURE set_updated_at_column();
  END IF;

  IF NOT EXISTS (
    SELECT 1 FROM pg_trigger WHERE tgname = 'set_updated_at_api_keys'
  ) THEN
    CREATE TRIGGER set_updated_at_api_keys
    BEFORE UPDATE ON api_keys
    FOR EACH ROW
    EXECUTE PROCEDURE set_updated_at_column();
  END IF;
END$$;

-- Add indexes for updated_at where useful
CREATE INDEX IF NOT EXISTS idx_goals_updated_at ON goals (updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_tasks_updated_at ON tasks (updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_executions_updated_at ON executions (updated_at DESC);
