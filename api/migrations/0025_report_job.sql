-- S2-06 — Scheduled report rollup job kind.
--
-- Report generation is a bounded background job so a schedule can keep rollups
-- warm and retention can run independently of request traffic.

ALTER TABLE job DROP CONSTRAINT job_kind_known;
ALTER TABLE job ADD CONSTRAINT job_kind_known CHECK (
    kind IN ('ingest', 'probe', 'normalize', 'reconcile', 'publish', 'import_state',
             'reassess', 'cleanup', 'report')
);

ALTER TABLE job_type_control DROP CONSTRAINT job_type_control_kind_known;
ALTER TABLE job_type_control ADD CONSTRAINT job_type_control_kind_known CHECK (
    kind IN ('ingest', 'probe', 'normalize', 'reconcile', 'publish', 'import_state',
             'reassess', 'cleanup', 'report')
);
ALTER TABLE job_schedule DROP CONSTRAINT job_schedule_kind_known;
ALTER TABLE job_schedule ADD CONSTRAINT job_schedule_kind_known CHECK (
    kind IN ('ingest', 'probe', 'normalize', 'reconcile', 'publish', 'import_state',
             'reassess', 'cleanup', 'report')
);
INSERT INTO job_type_control (kind, max_running) VALUES ('report', 1)
ON CONFLICT (kind) DO NOTHING;
