-- 009_validate_fks.sql
-- Validate previously-created NOT VALID foreign key constraints.
-- This script only attempts VALIDATE if the constraint exists and is not already valid.

DO $$
DECLARE
  v_exists boolean;
  v_not_valid boolean;
BEGIN
  SELECT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'fk_tasks_goal') INTO v_exists;
  IF v_exists THEN
    SELECT NOT convalidated FROM pg_constraint WHERE conname = 'fk_tasks_goal' INTO v_not_valid;
    IF v_not_valid THEN
      RAISE NOTICE 'Validating constraint fk_tasks_goal';
      EXECUTE 'ALTER TABLE tasks VALIDATE CONSTRAINT fk_tasks_goal';
    ELSE
      RAISE NOTICE 'Constraint fk_tasks_goal already validated, skipping';
    END IF;
  ELSE
    RAISE NOTICE 'Constraint fk_tasks_goal does not exist, skipping';
  END IF;

  SELECT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'fk_executions_goal') INTO v_exists;
  IF v_exists THEN
    SELECT NOT convalidated FROM pg_constraint WHERE conname = 'fk_executions_goal' INTO v_not_valid;
    IF v_not_valid THEN
      RAISE NOTICE 'Validating constraint fk_executions_goal';
      EXECUTE 'ALTER TABLE executions VALIDATE CONSTRAINT fk_executions_goal';
    ELSE
      RAISE NOTICE 'Constraint fk_executions_goal already validated, skipping';
    END IF;
  ELSE
    RAISE NOTICE 'Constraint fk_executions_goal does not exist, skipping';
  END IF;
END
$$;
