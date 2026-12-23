-- Artwork discovery and replacement manager (ADR-0100).
--
-- Additive schema for purpose-aware local discovery, durable work requests,
-- owner-scoped decisions and remote-provider provenance. Originals and
-- derivatives remain on Storage Volumes; every column here is scalar metadata.

ALTER TABLE artwork ADD COLUMN purpose TEXT NOT NULL DEFAULT 'unknown';
ALTER TABLE artwork ADD COLUMN visual_fingerprint TEXT;

UPDATE artwork SET purpose = CASE owner_kind
    WHEN 'artist' THEN 'artist_portrait'
    WHEN 'release' THEN 'front'
    ELSE 'other'
END
WHERE purpose = 'unknown' AND role = 'primary';

ALTER TABLE artwork ADD CONSTRAINT artwork_purpose_known CHECK (
    purpose IN ('front', 'back', 'booklet', 'packaging', 'disc', 'label', 'matrix',
                'artist_portrait', 'artist_logo', 'other', 'unknown')
);

CREATE INDEX artwork_owner_purpose_idx
    ON artwork (owner_kind, owner_public_id, purpose, role)
    WHERE retired_at IS NULL;

-- Typed external identifiers for Releases. Release Group and other provider
-- identifiers use explicit namespaces (for example musicbrainz_release_group),
-- never an overloaded release identifier.
CREATE TABLE release_external_identifier (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    release_id BIGINT NOT NULL REFERENCES release (id) ON DELETE CASCADE,
    namespace TEXT NOT NULL,
    value TEXT NOT NULL,
    status TEXT NOT NULL,
    evidence_ref TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT release_external_namespace_length CHECK (
        char_length(btrim(namespace)) BETWEEN 1 AND 100
    ),
    CONSTRAINT release_external_value_length CHECK (char_length(value) BETWEEN 1 AND 500),
    CONSTRAINT release_external_status_known CHECK (
        status IN ('accepted', 'conflict', 'rejected')
    ),
    CONSTRAINT release_external_accepted_needs_evidence CHECK (
        status <> 'accepted' OR char_length(btrim(coalesce(evidence_ref, ''))) > 0
    )
);

CREATE UNIQUE INDEX release_external_accepted_unique
    ON release_external_identifier (namespace, value)
    WHERE status = 'accepted';

CREATE INDEX release_external_release_idx
    ON release_external_identifier (release_id, namespace, status);

-- Compact provenance for one published artwork revision.
CREATE TABLE artwork_provenance (
    artwork_id BIGINT PRIMARY KEY REFERENCES artwork (id) ON DELETE CASCADE,
    provider TEXT NOT NULL,
    entity_kind TEXT,
    external_id TEXT,
    provider_image_id TEXT,
    source_reference TEXT,
    attribution TEXT,
    decision_evidence TEXT,
    policy_version TEXT NOT NULL DEFAULT 'v1',
    match_confidence TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT artwork_provenance_provider_length CHECK (
        char_length(btrim(provider)) BETWEEN 1 AND 100
    ),
    CONSTRAINT artwork_provenance_evidence_length CHECK (
        decision_evidence IS NULL OR char_length(decision_evidence) <= 2000
    )
);

-- Owner- and purpose-scoped corrections. An active exclusion is reversible and
-- never deletes the retained artwork revision.
CREATE TABLE artwork_exclusion (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    owner_kind TEXT NOT NULL,
    owner_public_id UUID NOT NULL,
    purpose TEXT NOT NULL,
    content_digest TEXT,
    visual_fingerprint TEXT,
    reason TEXT NOT NULL,
    request_public_id UUID,
    created_by TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    revoked_at TIMESTAMPTZ,
    revoked_by TEXT,
    CONSTRAINT artwork_exclusion_public_unique UNIQUE (public_id),
    CONSTRAINT artwork_exclusion_owner_known CHECK (owner_kind IN ('artist', 'release')),
    CONSTRAINT artwork_exclusion_purpose_known CHECK (
        purpose IN ('front', 'artist_portrait', 'artist_logo')
    ),
    CONSTRAINT artwork_exclusion_reason_known CHECK (
        reason IN ('incorrect', 'poor_quality', 'different_image')
    ),
    CONSTRAINT artwork_exclusion_subject_present CHECK (
        content_digest IS NOT NULL OR visual_fingerprint IS NOT NULL
    ),
    CONSTRAINT artwork_exclusion_digest_shape CHECK (
        content_digest IS NULL OR content_digest ~ '^[0-9a-f]{64}$'
    )
);

CREATE INDEX artwork_exclusion_owner_idx
    ON artwork_exclusion (owner_kind, owner_public_id, purpose)
    WHERE revoked_at IS NULL;

-- Explicit operator lock for an owner and purpose. A lock prevents automated
-- fills and replacements; an operator may release it.
CREATE TABLE artwork_lock (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    owner_kind TEXT NOT NULL,
    owner_public_id UUID NOT NULL,
    purpose TEXT NOT NULL,
    locked_by TEXT NOT NULL,
    reason TEXT NOT NULL,
    locked_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    released_at TIMESTAMPTZ,
    released_by TEXT,
    CONSTRAINT artwork_lock_owner_known CHECK (owner_kind IN ('artist', 'release')),
    CONSTRAINT artwork_lock_purpose_known CHECK (
        purpose IN ('front', 'artist_portrait', 'artist_logo')
    )
);

CREATE UNIQUE INDEX artwork_lock_active_unique
    ON artwork_lock (owner_kind, owner_public_id, purpose)
    WHERE released_at IS NULL;

-- Durable batch receipt. One row may contain explicit selected targets or a
-- server-resolved Artist-scoped missing set. Counts are committed outcomes.
CREATE TABLE artwork_search_batch (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    requested_by TEXT NOT NULL,
    trigger TEXT NOT NULL,
    scope_kind TEXT NOT NULL,
    artist_public_id UUID,
    purpose TEXT NOT NULL,
    preview BOOLEAN NOT NULL DEFAULT FALSE,
    status TEXT NOT NULL DEFAULT 'pending',
    total_targets INTEGER NOT NULL DEFAULT 0,
    processed INTEGER NOT NULL DEFAULT 0,
    filled INTEGER NOT NULL DEFAULT 0,
    replaced INTEGER NOT NULL DEFAULT 0,
    unchanged INTEGER NOT NULL DEFAULT 0,
    skipped INTEGER NOT NULL DEFAULT 0,
    failed INTEGER NOT NULL DEFAULT 0,
    needs_review INTEGER NOT NULL DEFAULT 0,
    night_date DATE,
    artist_after UUID,
    release_after UUID,
    error_code TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    started_at TIMESTAMPTZ,
    finished_at TIMESTAMPTZ,
    cancelled_at TIMESTAMPTZ,
    CONSTRAINT artwork_search_batch_public_unique UNIQUE (public_id),
    CONSTRAINT artwork_search_batch_trigger_known CHECK (
        trigger IN ('manual', 'nightly', 'ingest', 'replacement')
    ),
    CONSTRAINT artwork_search_batch_scope_known CHECK (
        scope_kind IN ('targets', 'artist_missing', 'nightly_missing')
    ),
    CONSTRAINT artwork_search_batch_purpose_known CHECK (
        purpose IN ('front', 'artist_portrait', 'artist_logo')
    ),
    CONSTRAINT artwork_search_batch_status_known CHECK (
        status IN ('pending', 'running', 'completed', 'cancelled', 'failed')
    ),
    CONSTRAINT artwork_search_batch_counts_nonnegative CHECK (
        total_targets >= 0 AND processed >= 0 AND filled >= 0 AND replaced >= 0
        AND unchanged >= 0 AND skipped >= 0 AND failed >= 0 AND needs_review >= 0
    )
);

CREATE UNIQUE INDEX artwork_search_batch_night_unique
    ON artwork_search_batch (night_date)
    WHERE trigger = 'nightly' AND night_date IS NOT NULL;

-- One public durable target. The expected primary/additional identity and
-- revision make publication conditional; an absent expected primary means a
-- fill. Outcome columns hold only safe reason codes and compact evidence.
CREATE TABLE artwork_search_target (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    batch_id BIGINT NOT NULL REFERENCES artwork_search_batch (id) ON DELETE CASCADE,
    owner_kind TEXT NOT NULL,
    owner_public_id UUID NOT NULL,
    purpose TEXT NOT NULL,
    intent TEXT NOT NULL,
    expected_artwork_public_id UUID,
    expected_revision INTEGER,
    expected_additional_public_id UUID,
    expected_additional_revision INTEGER,
    reason TEXT,
    state TEXT NOT NULL DEFAULT 'pending',
    attempts INTEGER NOT NULL DEFAULT 0,
    outcome_code TEXT,
    provider TEXT,
    result_artwork_public_id UUID,
    result_revision INTEGER,
    next_attempt_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT artwork_search_target_public_unique UNIQUE (public_id),
    CONSTRAINT artwork_search_target_owner_known CHECK (owner_kind IN ('artist', 'release')),
    CONSTRAINT artwork_search_target_purpose_known CHECK (
        purpose IN ('front', 'artist_portrait', 'artist_logo')
    ),
    CONSTRAINT artwork_search_target_intent_known CHECK (intent IN ('fill', 'replace')),
    CONSTRAINT artwork_search_target_state_known CHECK (
        state IN ('pending', 'running', 'succeeded', 'skipped', 'failed', 'needs_review', 'cancelled')
    ),
    CONSTRAINT artwork_search_target_reason_known CHECK (
        reason IS NULL OR reason IN ('incorrect', 'poor_quality', 'different_image')
    ),
    CONSTRAINT artwork_search_target_revision_positive CHECK (
        (expected_revision IS NULL OR expected_revision >= 1)
        AND (expected_additional_revision IS NULL OR expected_additional_revision >= 1)
    ),
    CONSTRAINT artwork_search_target_replace_needs_expected CHECK (
        (intent = 'fill' AND expected_artwork_public_id IS NULL AND expected_revision IS NULL)
        OR (intent = 'replace' AND (
            (expected_artwork_public_id IS NOT NULL AND expected_revision IS NOT NULL)
            OR (expected_additional_public_id IS NOT NULL AND expected_additional_revision IS NOT NULL)
        ))
    )
);

CREATE UNIQUE INDEX artwork_search_target_unique
    ON artwork_search_target (
        batch_id, owner_kind, owner_public_id, purpose,
        COALESCE(expected_artwork_public_id, '00000000-0000-0000-0000-000000000000'::uuid),
        COALESCE(expected_additional_public_id, '00000000-0000-0000-0000-000000000000'::uuid)
    );

CREATE INDEX artwork_search_target_pending_idx
    ON artwork_search_target (batch_id, state, id);

-- Bounded provider identity/negative cache. It stores decisions, never image
-- bytes or raw provider responses.
CREATE TABLE artwork_lookup_cache (
    owner_kind TEXT NOT NULL,
    owner_public_id UUID NOT NULL,
    purpose TEXT NOT NULL,
    provider TEXT NOT NULL,
    evidence_key TEXT NOT NULL,
    outcome TEXT NOT NULL,
    reason_code TEXT,
    expires_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (owner_kind, owner_public_id, purpose, provider, evidence_key),
    CONSTRAINT artwork_lookup_cache_owner_known CHECK (owner_kind IN ('artist', 'release')),
    CONSTRAINT artwork_lookup_cache_purpose_known CHECK (
        purpose IN ('front', 'artist_portrait', 'artist_logo')
    ),
    CONSTRAINT artwork_lookup_cache_outcome_known CHECK (
        outcome IN ('no_match', 'deferred', 'needs_review')
    )
);

CREATE INDEX artwork_lookup_cache_expiry_idx ON artwork_lookup_cache (expires_at);

-- Resumable keyset cursors for bounded nightly discovery, one per owner kind.
CREATE TABLE artwork_nightly_cursor (
    owner_kind TEXT PRIMARY KEY,
    after_public_id UUID,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT artwork_nightly_cursor_owner_known CHECK (owner_kind IN ('artist', 'release'))
);

-- Shared per-provider daily request and spend allowance. Values are counters,
-- not credentials.
CREATE TABLE artwork_provider_budget (
    provider TEXT NOT NULL,
    budget_day DATE NOT NULL,
    requests INTEGER NOT NULL DEFAULT 0,
    spend_micros BIGINT NOT NULL DEFAULT 0,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (provider, budget_day),
    CONSTRAINT artwork_provider_budget_counts_nonnegative CHECK (
        requests >= 0 AND spend_micros >= 0
    )
);

ALTER TABLE job DROP CONSTRAINT job_kind_known;
ALTER TABLE job ADD CONSTRAINT job_kind_known CHECK (
    kind IN ('ingest', 'auto_ingest', 'drop_janitor', 'probe', 'normalize',
             'reconcile', 'publish', 'import_state', 'reassess', 'cleanup', 'report',
             'review_reconcile', 'artwork_search')
);

ALTER TABLE job_type_control DROP CONSTRAINT job_type_control_kind_known;
ALTER TABLE job_type_control ADD CONSTRAINT job_type_control_kind_known CHECK (
    kind IN ('ingest', 'auto_ingest', 'drop_janitor', 'probe', 'normalize',
             'reconcile', 'publish', 'import_state', 'reassess', 'cleanup', 'report',
             'review_reconcile', 'artwork_search')
);

INSERT INTO job_type_control (kind, max_running, timeout_ms, batch_size)
VALUES ('artwork_search', 2, 7200000, 100)
ON CONFLICT (kind) DO NOTHING;

ALTER TABLE job_schedule DROP CONSTRAINT job_schedule_kind_known;
ALTER TABLE job_schedule ADD CONSTRAINT job_schedule_kind_known CHECK (
    kind IN ('ingest', 'auto_ingest', 'drop_janitor', 'probe', 'normalize',
             'reconcile', 'publish', 'import_state', 'reassess', 'cleanup', 'report',
             'review_reconcile', 'artwork_search')
);
