-- Schedules are retired, not physically deleted: occurrence/job history and
-- foreign keys must survive schedule lifecycle changes.
ALTER TABLE job_schedule
    ADD COLUMN retired_at TIMESTAMPTZ,
    ADD COLUMN retired_by TEXT,
    ADD CONSTRAINT job_schedule_retired_pair CHECK (
        (retired_at IS NULL AND retired_by IS NULL)
        OR (retired_at IS NOT NULL AND retired_by IS NOT NULL)
    );

CREATE INDEX job_schedule_active_idx ON job_schedule (enabled, next_run_at)
    WHERE retired_at IS NULL;
