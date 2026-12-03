-- AUTO-INGEST — drop-and-forget ingestion.
--
-- A per-volume `auto_ingest` schedule scans the reserved inbound drop directory
-- (`<volume>/inbound/incoming` by default) on the scheduler interval and enqueues
-- one bounded `ingest` job per Release directory that is new or changed since the
-- last accepted scan. Operators control each watcher through the existing job
-- schedule surface (enable/disable, interval, retire, run-due); retiring a
-- watcher is permanent and is never recreated by the seeder.
--
-- `auto_ingest_album_state` records the content signature and the enqueueing job
-- per watched directory so repeated scans are idempotent: an unchanged directory
-- never re-enqueues, and a directory with a live or terminal-but-unchanged
-- enqueue never races itself.

ALTER TABLE job DROP CONSTRAINT job_kind_known;
ALTER TABLE job ADD CONSTRAINT job_kind_known CHECK (
    kind IN ('ingest', 'auto_ingest', 'probe', 'normalize', 'reconcile', 'publish',
             'import_state', 'reassess', 'cleanup', 'report')
);

ALTER TABLE job_type_control DROP CONSTRAINT job_type_control_kind_known;
ALTER TABLE job_type_control ADD CONSTRAINT job_type_control_kind_known CHECK (
    kind IN ('ingest', 'auto_ingest', 'probe', 'normalize', 'reconcile', 'publish',
             'import_state', 'reassess', 'cleanup', 'report')
);
INSERT INTO job_type_control (kind, max_running, timeout_ms) VALUES ('auto_ingest', 1, 120000)
ON CONFLICT (kind) DO NOTHING;

ALTER TABLE job_schedule DROP CONSTRAINT job_schedule_kind_known;
ALTER TABLE job_schedule ADD CONSTRAINT job_schedule_kind_known CHECK (
    kind IN ('ingest', 'auto_ingest', 'probe', 'normalize', 'reconcile', 'publish',
             'import_state', 'reassess', 'cleanup', 'report')
);

CREATE TABLE auto_ingest_album_state (
    schedule_id BIGINT NOT NULL REFERENCES job_schedule (id) ON DELETE CASCADE,
    source_path TEXT NOT NULL,
    signature TEXT NOT NULL,
    last_job_id BIGINT REFERENCES job (id) ON DELETE SET NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (schedule_id, source_path),
    CONSTRAINT auto_ingest_album_state_path_nonempty CHECK (source_path <> ''),
    CONSTRAINT auto_ingest_signature_hex CHECK (signature ~ '^[0-9a-f]{64}$')
);
