-- S2-05 — Job controls, schedules, cancellation/progress and capabilities.
--
-- Scalar metadata only. Transient progress is stored as a single snapshot row per
-- job, not as an unbounded event history.

CREATE TABLE account_capability (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    account_id BIGINT NOT NULL REFERENCES account (id),
    capability TEXT NOT NULL,
    granted_by TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    revoked_at TIMESTAMPTZ,
    CONSTRAINT account_capability_known CHECK (
        capability IN (
            'admin_jobs', 'admin_catalog', 'admin_storage', 'admin_providers',
            'admin_reports', 'admin_accounts'
        )
    ),
    CONSTRAINT account_capability_actor_length CHECK (
        char_length(btrim(granted_by)) BETWEEN 1 AND 200
    )
);

CREATE UNIQUE INDEX account_capability_active_unique
    ON account_capability (account_id, capability) WHERE revoked_at IS NULL;

CREATE TABLE operations_audit (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    target TEXT NOT NULL,
    detail TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT operations_audit_actor_length CHECK (char_length(btrim(actor)) BETWEEN 1 AND 200),
    CONSTRAINT operations_audit_action_length CHECK (char_length(btrim(action)) BETWEEN 1 AND 100),
    CONSTRAINT operations_audit_target_length CHECK (char_length(btrim(target)) BETWEEN 1 AND 300),
    CONSTRAINT operations_audit_detail_length CHECK (char_length(detail) BETWEEN 1 AND 2000)
);

CREATE TABLE job_type_control (
    kind TEXT PRIMARY KEY,
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    paused BOOLEAN NOT NULL DEFAULT FALSE,
    max_running INTEGER NOT NULL DEFAULT 2,
    priority_delta SMALLINT NOT NULL DEFAULT 0,
    timeout_ms BIGINT NOT NULL DEFAULT 600000,
    max_attempts INTEGER NOT NULL DEFAULT 3,
    retry_delay_ms BIGINT NOT NULL DEFAULT 60000,
    batch_size INTEGER NOT NULL DEFAULT 1,
    revision BIGINT NOT NULL DEFAULT 1,
    updated_by TEXT NOT NULL DEFAULT 'system',
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT job_type_control_kind_known CHECK (
        kind IN ('ingest', 'probe', 'normalize', 'reconcile', 'publish', 'import_state',
                 'reassess', 'cleanup')
    ),
    CONSTRAINT job_type_control_max_running_nonnegative CHECK (max_running >= 0),
    CONSTRAINT job_type_control_timeout_positive CHECK (timeout_ms > 0),
    CONSTRAINT job_type_control_attempts_positive CHECK (max_attempts >= 1),
    CONSTRAINT job_type_control_retry_delay_nonnegative CHECK (retry_delay_ms >= 0),
    CONSTRAINT job_type_control_batch_positive CHECK (batch_size >= 1),
    CONSTRAINT job_type_control_revision_positive CHECK (revision >= 1)
);

INSERT INTO job_type_control (kind, max_running) VALUES
    ('ingest', 2), ('probe', 2), ('normalize', 1), ('reconcile', 1),
    ('publish', 2), ('import_state', 1), ('reassess', 1), ('cleanup', 1);

CREATE TABLE job_schedule (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    kind TEXT NOT NULL,
    interval_ms BIGINT NOT NULL,
    next_run_at TIMESTAMPTZ NOT NULL,
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    overlap_policy TEXT NOT NULL DEFAULT 'coalesce',
    last_run_at TIMESTAMPTZ,
    revision BIGINT NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_by TEXT NOT NULL,
    CONSTRAINT job_schedule_public_id_unique UNIQUE (public_id),
    CONSTRAINT job_schedule_kind_known CHECK (
        kind IN ('ingest', 'probe', 'normalize', 'reconcile', 'publish', 'import_state',
                 'reassess', 'cleanup')
    ),
    CONSTRAINT job_schedule_interval_positive CHECK (interval_ms > 0),
    CONSTRAINT job_schedule_policy_known CHECK (overlap_policy IN ('coalesce', 'skip', 'queue')),
    CONSTRAINT job_schedule_revision_positive CHECK (revision >= 1)
);

CREATE INDEX job_schedule_due_idx ON job_schedule (enabled, next_run_at);

-- A scheduled occurrence is one job. The unique key makes missed-run coalescing
-- idempotent under retries and concurrent schedulers.
CREATE TABLE job_schedule_occurrence (
    schedule_id BIGINT NOT NULL REFERENCES job_schedule (id),
    occurrence_at TIMESTAMPTZ NOT NULL,
    job_id BIGINT REFERENCES job (id),
    PRIMARY KEY (schedule_id, occurrence_at)
);

ALTER TABLE job
    ADD COLUMN cancel_requested_at TIMESTAMPTZ,
    ADD COLUMN dedupe_key TEXT,
    ADD CONSTRAINT job_dedupe_key_length CHECK (
        dedupe_key IS NULL OR char_length(dedupe_key) BETWEEN 1 AND 300
    );

CREATE UNIQUE INDEX job_dedupe_key_unique ON job (dedupe_key) WHERE dedupe_key IS NOT NULL;

CREATE TABLE job_progress (
    job_id BIGINT PRIMARY KEY REFERENCES job (id) ON DELETE CASCADE,
    stage TEXT NOT NULL,
    percent SMALLINT,
    bytes_processed BIGINT,
    updated_by TEXT NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT job_progress_stage_length CHECK (char_length(btrim(stage)) BETWEEN 1 AND 100),
    CONSTRAINT job_progress_percent_range CHECK (percent IS NULL OR percent BETWEEN 0 AND 100),
    CONSTRAINT job_progress_bytes_nonnegative CHECK (bytes_processed IS NULL OR bytes_processed >= 0)
);
