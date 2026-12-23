-- Register the optional local MusicBrainz PostgreSQL mirror sync job kind
-- (ADR-0104). The mirror data itself lives in a separate logical database and
-- never enters the Melodee catalog database or its backups.

ALTER TABLE job DROP CONSTRAINT job_kind_known;
ALTER TABLE job ADD CONSTRAINT job_kind_known CHECK (
    kind IN ('ingest', 'auto_ingest', 'drop_janitor', 'probe', 'normalize',
             'reconcile', 'publish', 'import_state', 'reassess', 'cleanup', 'report',
             'review_reconcile', 'artwork_search', 'musicbrainz_sync')
);

ALTER TABLE job_type_control DROP CONSTRAINT job_type_control_kind_known;
ALTER TABLE job_type_control ADD CONSTRAINT job_type_control_kind_known CHECK (
    kind IN ('ingest', 'auto_ingest', 'drop_janitor', 'probe', 'normalize',
             'reconcile', 'publish', 'import_state', 'reassess', 'cleanup', 'report',
             'review_reconcile', 'artwork_search', 'musicbrainz_sync')
);

-- Single concurrent sync with an 8-hour timeout for multi-gigabyte download +
-- streaming COPY import.
INSERT INTO job_type_control (kind, max_running, timeout_ms, batch_size)
VALUES ('musicbrainz_sync', 1, 28800000, 1)
ON CONFLICT (kind) DO NOTHING;

ALTER TABLE job_schedule DROP CONSTRAINT job_schedule_kind_known;
ALTER TABLE job_schedule ADD CONSTRAINT job_schedule_kind_known CHECK (
    kind IN ('ingest', 'auto_ingest', 'drop_janitor', 'probe', 'normalize',
             'reconcile', 'publish', 'import_state', 'reassess', 'cleanup', 'report',
             'review_reconcile', 'artwork_search', 'musicbrainz_sync')
);
