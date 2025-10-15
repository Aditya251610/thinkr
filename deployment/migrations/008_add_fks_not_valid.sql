-- 008_add_fks_not_valid.sql
-- Add foreign key constraints as NOT VALID so the migration won't fail
-- on databases that contain orphaned rows. Operators should run the
-- orphan-check script, reconcile data, then VALIDATE the constraints.

-- Add fk for tasks -> goals (NOT VALID)
DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint WHERE conname = 'fk_tasks_goal'
  ) THEN
    EXECUTE 'ALTER TABLE tasks ADD CONSTRAINT fk_tasks_goal FOREIGN KEY (goal_id) REFERENCES goals(id) NOT VALID';
  ELSE
    RAISE NOTICE 'Constraint fk_tasks_goal already exists, skipping';
  END IF;
EXCEPTION WHEN others THEN
  RAISE NOTICE 'Skipping creation of fk_tasks_goal: %', SQLERRM;
END
$$;

-- Add fk for executions -> goals (NOT VALID)
DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint WHERE conname = 'fk_executions_goal'
  ) THEN
    EXECUTE 'ALTER TABLE executions ADD CONSTRAINT fk_executions_goal FOREIGN KEY (goal_id) REFERENCES goals(id) NOT VALID';
  ELSE
    RAISE NOTICE 'Constraint fk_executions_goal already exists, skipping';
  END IF;
EXCEPTION WHEN others THEN
  RAISE NOTICE 'Skipping creation of fk_executions_goal: %', SQLERRM;
END
$$;

-- Create indexes if they don't already exist (idempotent)
DO $$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace WHERE c.relname = 'idx_tasks_goal_id') THEN
    EXECUTE 'CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_tasks_goal_id ON tasks (goal_id)';
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace WHERE c.relname = 'idx_executions_goal_id') THEN
    EXECUTE 'CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_executions_goal_id ON executions (goal_id)';
  END IF;
EXCEPTION WHEN others THEN
  RAISE NOTICE 'Index creation skipped or ran into error: %', SQLERRM;
END
$$;

-- Notes:
-- 1) After applying this migration, run the orphan-check script to
--    discover orphaned references and reconcile them (insert placeholders
--    or delete/archive orphans).
-- 2) Once the data is clean, run:
--      ALTER TABLE tasks VALIDATE CONSTRAINT fk_tasks_goal;
--      ALTER TABLE executions VALIDATE CONSTRAINT fk_executions_goal;
--    to make the constraints fully enforced.
