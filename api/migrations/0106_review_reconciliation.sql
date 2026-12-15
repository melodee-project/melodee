-- ADR-0089: durable per-source state for open-review reconciliation.
--
-- The reconciliation job re-enqueues ingestion for sources that still carry an
-- open review case, so an extractor improvement (ADR-0085 year discovery) or an
-- operator media edit heals the case on a later cycle instead of waiting for a
-- release. This table remembers, per inbound source path, the content signature
-- seen at the last evaluation, when that evaluation was attempted, and how many
-- consecutive re-evaluations have run without the source ingesting. The count
-- drives exponential backoff so a genuinely unfixable source is not retried
-- every cycle; a signature change resets it.
--
-- Keyed by source_path (the review's own source identity). A successful ingest
-- closes the review, after which the source is no longer a reconciliation
-- candidate; the row is retained as bounded, auditable history.

CREATE TABLE review_reconciliation_state (
    source_path TEXT PRIMARY KEY,
    last_signature TEXT,
    last_attempt_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    reevaluation_count INTEGER NOT NULL DEFAULT 0,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT review_reconciliation_path_length CHECK (
        char_length(btrim(source_path)) BETWEEN 1 AND 1000
    ),
    CONSTRAINT review_reconciliation_count_positive CHECK (reevaluation_count >= 0)
);

CREATE INDEX review_reconciliation_attempt_idx ON review_reconciliation_state (last_attempt_at);

COMMENT ON TABLE review_reconciliation_state IS
    'ADR-0089 per-source reconciliation state: last evaluated signature, last attempt time and consecutive re-evaluation count for sources that still carry an open review.';

-- Register the internal job kind, mirroring the drop-janitor registration
-- (migration 0099): extend the job / job_type_control / job_schedule kind
-- checks and give the reconciler a single-instance type control. The kind is
-- internal; it is not exposed on the public API contract.
ALTER TABLE job DROP CONSTRAINT job_kind_known;
ALTER TABLE job ADD CONSTRAINT job_kind_known CHECK (
    kind IN ('ingest', 'auto_ingest', 'drop_janitor', 'probe', 'normalize',
             'reconcile', 'publish', 'import_state', 'reassess', 'cleanup', 'report',
             'review_reconcile')
);

ALTER TABLE job_type_control DROP CONSTRAINT job_type_control_kind_known;
ALTER TABLE job_type_control ADD CONSTRAINT job_type_control_kind_known CHECK (
    kind IN ('ingest', 'auto_ingest', 'drop_janitor', 'probe', 'normalize',
             'reconcile', 'publish', 'import_state', 'reassess', 'cleanup', 'report',
             'review_reconcile')
);
-- One reconciler at a time; it only selects, checks signatures and enqueues,
-- so a short timeout is ample even for a full backlog batch. The batch bound
-- caps how many open-review sources one cycle examines; 200 drains a large
-- stale backlog over successive cycles without flooding the ingest queue.
INSERT INTO job_type_control (kind, max_running, timeout_ms, batch_size)
VALUES ('review_reconcile', 1, 300000, 200)
ON CONFLICT (kind) DO NOTHING;

ALTER TABLE job_schedule DROP CONSTRAINT job_schedule_kind_known;
ALTER TABLE job_schedule ADD CONSTRAINT job_schedule_kind_known CHECK (
    kind IN ('ingest', 'auto_ingest', 'drop_janitor', 'probe', 'normalize',
             'reconcile', 'publish', 'import_state', 'reassess', 'cleanup', 'report',
             'review_reconcile')
);