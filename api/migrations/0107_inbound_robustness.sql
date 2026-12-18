-- Robust inbound source processing (ADR-0094).
--
-- 1. Record the source-metadata policy revision that accepted a directory so a
--    parser/extractor change re-arms previously stable-handled terminal failures
--    instead of leaving them skipped forever (ADR-0055 continuation).
-- 2. Allow an operator to ignore/quarantine a source path from the inbound
--    diagnostics surface without deleting media; retry clears the state.
-- 3. Deduplicate open ingestion review cases per source path/subject/reason and
--    enforce one current open case at the database layer.

ALTER TABLE auto_ingest_album_state
    ADD COLUMN source_revision INTEGER NOT NULL DEFAULT 0,
    ADD COLUMN ignored_at TIMESTAMPTZ,
    ADD COLUMN ignored_by TEXT,
    ADD COLUMN ignore_reason TEXT;

ALTER TABLE auto_ingest_album_state
    ADD CONSTRAINT auto_ingest_source_revision_positive CHECK (source_revision >= 0),
    ADD CONSTRAINT auto_ingest_ignored_actor_length CHECK (
        ignored_by IS NULL OR char_length(btrim(ignored_by)) BETWEEN 1 AND 200
    ),
    ADD CONSTRAINT auto_ingest_ignore_reason_length CHECK (
        ignore_reason IS NULL OR char_length(btrim(ignore_reason)) BETWEEN 1 AND 1000
    );

CREATE INDEX auto_ingest_album_state_ignored_idx
    ON auto_ingest_album_state (schedule_id) WHERE ignored_at IS NOT NULL;

-- Resolve existing duplicate open cases before enforcing uniqueness. Keep the
-- newest open row for each (source_path, subject, reason_code); older duplicates
-- are retained as history with an automatic supersession note (never deleted).
WITH ranked AS (
    SELECT id,
           row_number() OVER (
               PARTITION BY source_path, subject, reason_code
               ORDER BY created_at DESC, id DESC
           ) AS rn
    FROM ingestion_review
    WHERE state = 'open' AND source_path IS NOT NULL AND btrim(source_path) <> ''
)
UPDATE ingestion_review r
SET state = 'rejected',
    resolved_at = now(),
    resolution_note = 'superseded duplicate open review during ADR-0094 deduplication'
FROM ranked
WHERE r.id = ranked.id AND ranked.rn > 1;

CREATE UNIQUE INDEX ingestion_review_open_source_identity_unique
    ON ingestion_review (source_path, subject, reason_code)
    WHERE state = 'open' AND source_path IS NOT NULL AND btrim(source_path) <> '';

COMMENT ON COLUMN auto_ingest_album_state.source_revision IS
    'Source metadata/extraction policy revision that produced this scan state (ADR-0094).';
COMMENT ON COLUMN auto_ingest_album_state.ignored_at IS
    'Operator ignore/quarantine timestamp; the watcher skips this path until retry/unignore (ADR-0094).';
COMMENT ON INDEX ingestion_review_open_source_identity_unique IS
    'One current open review per source_path/subject/reason (ADR-0094).';
