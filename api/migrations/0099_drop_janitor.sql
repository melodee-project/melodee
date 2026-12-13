-- DROP JANITOR — bounded reclamation of processed inbound residue (ADR-0067).
--
-- A per-volume `drop_janitor` schedule classifies every directory beneath the
-- reserved inbound drop and, only in enforce mode, reclaims directories that a
-- hidden signature-bound `.melodee-processed.json` receipt or the catalog
-- ledger verifies as fully processed. It reuses the existing `.consumed`
-- rename-then-purge mechanism and the job/schedule control surface; this
-- migration only registers the internal job kind. There is no new table: the
-- dry-run report is a bounded `report_snapshot` payload and per-directory
-- receipts are filesystem artifacts.

ALTER TABLE job DROP CONSTRAINT job_kind_known;
ALTER TABLE job ADD CONSTRAINT job_kind_known CHECK (
    kind IN ('ingest', 'auto_ingest', 'drop_janitor', 'probe', 'normalize',
             'reconcile', 'publish', 'import_state', 'reassess', 'cleanup', 'report')
);

ALTER TABLE job_type_control DROP CONSTRAINT job_type_control_kind_known;
ALTER TABLE job_type_control ADD CONSTRAINT job_type_control_kind_known CHECK (
    kind IN ('ingest', 'auto_ingest', 'drop_janitor', 'probe', 'normalize',
             'reconcile', 'publish', 'import_state', 'reassess', 'cleanup', 'report')
);
INSERT INTO job_type_control (kind, max_running, timeout_ms) VALUES ('drop_janitor', 1, 300000)
ON CONFLICT (kind) DO NOTHING;

ALTER TABLE job_schedule DROP CONSTRAINT job_schedule_kind_known;
ALTER TABLE job_schedule ADD CONSTRAINT job_schedule_kind_known CHECK (
    kind IN ('ingest', 'auto_ingest', 'drop_janitor', 'probe', 'normalize',
             'reconcile', 'publish', 'import_state', 'reassess', 'cleanup', 'report')
);

-- The dry-run report is a bounded report snapshot. Extend the existing kind
-- check rather than adding a table; the read surface stays unchanged.
ALTER TABLE report_snapshot DROP CONSTRAINT report_snapshot_kind_known;
ALTER TABLE report_snapshot ADD CONSTRAINT report_snapshot_kind_known CHECK (
    kind IN ('catalog', 'storage', 'quality', 'jobs', 'providers', 'drop_janitor')
);
