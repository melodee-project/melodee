-- S0-07 — Durable jobs, limits, attempts and leases.
--
-- Jobs are durable rows, not in-memory tasks. Admission reads the current limit
-- revision and claims one queued row with `FOR UPDATE SKIP LOCKED`, so competing
-- workers cannot take the same job. Every claim increments `owner_epoch`; a
-- completion from an older epoch is refused by the update predicate.
--
-- No binary columns: states, counters, resource names and timestamps only.

CREATE TABLE job_limit_revision (
    revision BIGINT PRIMARY KEY,
    global_limit INTEGER NOT NULL,
    paused BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT job_limit_global_nonnegative CHECK (global_limit >= 0)
);

CREATE TABLE job_type_limit (
    revision BIGINT NOT NULL REFERENCES job_limit_revision (revision),
    kind TEXT NOT NULL,
    max_running INTEGER NOT NULL,
    CONSTRAINT job_type_limit_positive CHECK (max_running >= 0),
    PRIMARY KEY (revision, kind)
);

CREATE TABLE job_resource_limit (
    revision BIGINT NOT NULL REFERENCES job_limit_revision (revision),
    resource TEXT NOT NULL,
    max_in_use INTEGER NOT NULL,
    CONSTRAINT job_resource_limit_nonnegative CHECK (max_in_use >= 0),
    CONSTRAINT job_resource_known CHECK (resource IN ('cpu', 'subprocess', 'io', 'network')),
    PRIMARY KEY (revision, resource)
);

CREATE TABLE job (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    kind TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'queued',
    priority SMALLINT NOT NULL DEFAULT 0,
    attempts INTEGER NOT NULL DEFAULT 0,
    max_attempts INTEGER NOT NULL DEFAULT 3,
    owner_epoch BIGINT NOT NULL DEFAULT 0,
    lease_owner TEXT,
    lease_expires_at TIMESTAMPTZ,
    run_after TIMESTAMPTZ NOT NULL DEFAULT now(),
    failure_class TEXT,
    reason_code TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT job_public_id_unique UNIQUE (public_id),
    CONSTRAINT job_kind_known CHECK (
        kind IN ('ingest', 'probe', 'normalize', 'reconcile', 'publish', 'import_state',
                 'reassess', 'cleanup')
    ),
    CONSTRAINT job_state_known CHECK (
        state IN ('queued', 'running', 'succeeded', 'failed', 'cancelled')
    ),
    CONSTRAINT job_attempts_valid CHECK (attempts >= 0 AND max_attempts >= 1),
    CONSTRAINT job_failure_class_known CHECK (
        failure_class IS NULL OR failure_class IN ('transient', 'permanent')
    ),
    -- A running job always has an owner and a lease deadline.
    CONSTRAINT job_running_has_lease CHECK (
        state <> 'running' OR (lease_owner IS NOT NULL AND lease_expires_at IS NOT NULL)
    )
);

CREATE INDEX job_claim_idx ON job (state, priority DESC, run_after, id);

CREATE TABLE job_resource_requirement (
    job_id BIGINT NOT NULL REFERENCES job (id) ON DELETE CASCADE,
    resource TEXT NOT NULL,
    CONSTRAINT job_resource_requirement_known CHECK (
        resource IN ('cpu', 'subprocess', 'io', 'network')
    ),
    PRIMARY KEY (job_id, resource)
);

CREATE TABLE job_attempt (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    job_id BIGINT NOT NULL REFERENCES job (id),
    attempt_number INTEGER NOT NULL,
    started_at TIMESTAMPTZ NOT NULL,
    finished_at TIMESTAMPTZ,
    outcome TEXT,
    reason_code TEXT,
    CONSTRAINT job_attempt_public_id_unique UNIQUE (public_id),
    CONSTRAINT job_attempt_number_positive CHECK (attempt_number > 0),
    CONSTRAINT job_attempt_outcome_known CHECK (
        outcome IS NULL OR outcome IN ('succeeded', 'failed', 'cancelled')
    ),
    CONSTRAINT job_attempt_unique UNIQUE (job_id, attempt_number),
    CONSTRAINT job_attempt_finished_after_start CHECK (
        finished_at IS NULL OR finished_at >= started_at
    )
);

CREATE INDEX job_attempt_job_idx ON job_attempt (job_id);

-- Reference limits: 4 global, at most 2 concurrent subprocesses, 2 network jobs.
INSERT INTO job_limit_revision (revision, global_limit, paused) VALUES (1, 4, FALSE);
INSERT INTO job_resource_limit (revision, resource, max_in_use) VALUES
    (1, 'cpu', 4), (1, 'subprocess', 2), (1, 'io', 4), (1, 'network', 2);
