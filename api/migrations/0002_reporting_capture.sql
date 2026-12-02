-- S0-04 — Reporting capture contract (operations, attempts, effects, milestones,
-- listening events).
--
-- Design rules encoded here:
--   * the grain is the operation and its source generation; a retry is a new
--     ingestion_attempt row, never a second effect;
--   * UNIQUE (operation_id, source_generation) makes "one observable effect per
--     operation generation" a database fact, not a convention;
--   * attempts and effects are separate tables with separate counters;
--   * milestones are one row per (operation, generation, milestone) with a single
--     durable instant, so a retry cannot rewrite history;
--   * listening events carry a client event identity, so a replay is idempotent;
--   * every column is scalar metadata. No binary object, blob or encoded payload,
--     including for histograms or event batches (histograms are integer buckets in
--     the reporting layer, not stored here).
--
-- Deferred: statistical rollups/snapshots (S1-03/S2-06), provider diagnostics,
-- job tables (S0-07). No table here is a second source of truth for the Catalog.

CREATE TABLE ingestion_operation (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    operation_kind TEXT NOT NULL,
    source_namespace TEXT NOT NULL,
    source_generation INTEGER NOT NULL,
    discovered_at TIMESTAMPTZ NOT NULL,
    ready_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ingestion_operation_public_id_unique UNIQUE (public_id),
    CONSTRAINT ingestion_operation_kind_known CHECK (
        operation_kind IN ('ingest', 'reconcile', 'reassess', 'import_state')
    ),
    CONSTRAINT ingestion_operation_namespace_length CHECK (
        char_length(btrim(source_namespace)) BETWEEN 1 AND 200
    ),
    CONSTRAINT ingestion_operation_generation_positive CHECK (source_generation > 0),
    CONSTRAINT ingestion_operation_ready_after_discovery CHECK (
        ready_at IS NULL OR ready_at >= discovered_at
    )
);

CREATE INDEX ingestion_operation_discovered_idx ON ingestion_operation (discovered_at);

CREATE TABLE ingestion_attempt (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    operation_id BIGINT NOT NULL REFERENCES ingestion_operation (id),
    started_at TIMESTAMPTZ NOT NULL,
    finished_at TIMESTAMPTZ,
    terminal_outcome TEXT,
    reason_code TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ingestion_attempt_public_id_unique UNIQUE (public_id),
    CONSTRAINT ingestion_attempt_terminal_known CHECK (
        terminal_outcome IS NULL OR terminal_outcome IN (
            'new_publication', 'equivalent_reused', 'preferred_upgraded',
            'catalog_only_improvement', 'rejected', 'review_required', 'failed'
        )
    ),
    CONSTRAINT ingestion_attempt_finished_after_start CHECK (
        finished_at IS NULL OR finished_at >= started_at
    )
);

CREATE INDEX ingestion_attempt_operation_idx ON ingestion_attempt (operation_id);

CREATE TABLE ingestion_effect (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    operation_id BIGINT NOT NULL REFERENCES ingestion_operation (id),
    attempt_id BIGINT NOT NULL REFERENCES ingestion_attempt (id),
    source_generation INTEGER NOT NULL,
    terminal_outcome TEXT NOT NULL,
    audio_disposition TEXT NOT NULL,
    membership_action TEXT NOT NULL,
    metadata_effect TEXT NOT NULL,
    reason_code TEXT,
    tracks_created INTEGER NOT NULL DEFAULT 0,
    tracks_reused INTEGER NOT NULL DEFAULT 0,
    artists_created INTEGER NOT NULL DEFAULT 0,
    releases_created INTEGER NOT NULL DEFAULT 0,
    memberships_added INTEGER NOT NULL DEFAULT 0,
    assets_created INTEGER NOT NULL DEFAULT 0,
    assets_reused INTEGER NOT NULL DEFAULT 0,
    metadata_fields_updated INTEGER NOT NULL DEFAULT 0,
    policy_revision INTEGER NOT NULL,
    registry_version INTEGER NOT NULL,
    committed_at TIMESTAMPTZ NOT NULL,
    CONSTRAINT ingestion_effect_public_id_unique UNIQUE (public_id),
    -- The observable effect is unique per operation generation.
    CONSTRAINT ingestion_effect_one_per_generation UNIQUE (operation_id, source_generation),
    CONSTRAINT ingestion_effect_generation_positive CHECK (source_generation > 0),
    CONSTRAINT ingestion_effect_terminal_committed CHECK (
        terminal_outcome IN (
            'new_publication', 'equivalent_reused', 'preferred_upgraded',
            'catalog_only_improvement'
        )
    ),
    CONSTRAINT ingestion_effect_audio_known CHECK (
        audio_disposition IN ('new_asset', 'reused_asset', 'upgraded_asset', 'not_required', 'unknown')
    ),
    CONSTRAINT ingestion_effect_membership_known CHECK (
        membership_action IN ('added', 'already_present', 'not_applicable')
    ),
    CONSTRAINT ingestion_effect_metadata_known CHECK (
        metadata_effect IN ('updated', 'locked_retained', 'unchanged')
    ),
    CONSTRAINT ingestion_effect_counters_nonnegative CHECK (
        tracks_created >= 0 AND tracks_reused >= 0 AND artists_created >= 0
        AND releases_created >= 0 AND memberships_added >= 0
        AND assets_created >= 0 AND assets_reused >= 0
        AND metadata_fields_updated >= 0
    ),
    -- An effect must have committed something; a rejection is an attempt outcome.
    CONSTRAINT ingestion_effect_has_counters CHECK (
        tracks_created + tracks_reused + artists_created + releases_created
        + memberships_added + assets_created + assets_reused
        + metadata_fields_updated > 0
    ),
    CONSTRAINT ingestion_effect_policy_revision_positive CHECK (policy_revision > 0)
);

CREATE INDEX ingestion_effect_committed_idx ON ingestion_effect (committed_at);
CREATE INDEX ingestion_effect_attempt_idx ON ingestion_effect (attempt_id);

CREATE TABLE ingestion_milestone (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    operation_id BIGINT NOT NULL REFERENCES ingestion_operation (id),
    source_generation INTEGER NOT NULL,
    milestone TEXT NOT NULL,
    occurred_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ingestion_milestone_once UNIQUE (operation_id, source_generation, milestone),
    CONSTRAINT ingestion_milestone_known CHECK (
        milestone IN (
            'discovered', 'ready', 'claimed', 'inspected', 'resolved', 'assessed',
            'normalized', 'published', 'committed', 'searchable', 'playable', 'finalized'
        )
    ),
    CONSTRAINT ingestion_milestone_generation_positive CHECK (source_generation > 0)
);

CREATE TABLE listening_event (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    listener_namespace TEXT NOT NULL,
    listener_id TEXT NOT NULL,
    event_namespace TEXT NOT NULL,
    event_value TEXT NOT NULL,
    track_id BIGINT NOT NULL REFERENCES track (id),
    membership_id BIGINT REFERENCES release_membership (id),
    occurred_at TIMESTAMPTZ NOT NULL,
    received_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    played_ms BIGINT NOT NULL,
    playback_source TEXT NOT NULL,
    completion_status TEXT NOT NULL,
    qualification TEXT NOT NULL,
    policy_revision INTEGER NOT NULL,
    CONSTRAINT listening_event_public_id_unique UNIQUE (public_id),
    -- A replayed client event is the same event, not a second play.
    CONSTRAINT listening_event_identity_unique UNIQUE (
        listener_namespace, event_namespace, event_value
    ),
    CONSTRAINT listening_event_namespace_length CHECK (
        char_length(btrim(listener_namespace)) BETWEEN 1 AND 200
        AND char_length(btrim(event_namespace)) BETWEEN 1 AND 200
        AND char_length(btrim(event_value)) BETWEEN 1 AND 200
    ),
    CONSTRAINT listening_event_played_nonnegative CHECK (played_ms >= 0),
    CONSTRAINT listening_event_source_known CHECK (
        playback_source IN ('native_api', 'opensubsonic', 'jellyfin', 'import')
    ),
    CONSTRAINT listening_event_completion_known CHECK (
        completion_status IN ('completed', 'skipped', 'interrupted', 'unknown')
    ),
    CONSTRAINT listening_event_qualification_known CHECK (
        qualification IN ('qualified', 'not_qualified', 'unknown_coverage')
    ),
    CONSTRAINT listening_event_policy_revision_positive CHECK (policy_revision > 0)
);

CREATE INDEX listening_event_track_idx ON listening_event (track_id, occurred_at);
CREATE INDEX listening_event_listener_idx
    ON listening_event (listener_namespace, listener_id, occurred_at);
