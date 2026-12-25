-- Curations, Acclaim and Accolades (ADR-0106, ADR-0107, ADR-0108, ADR-0109).
--
-- Additive metadata schema. Source evidence and drafts are stored as normalized
-- scalar/JSON facts; uploaded documents, images and optional captures never enter
-- PostgreSQL. All scoring values are exact integer micro-points.

CREATE TABLE curation_source (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    source_key TEXT NOT NULL,
    display_name TEXT NOT NULL,
    provenance_kind TEXT NOT NULL,
    canonical_origin TEXT,
    weight_scaled INTEGER NOT NULL DEFAULT 10000,
    default_template_key TEXT,
    extraction_profile JSONB NOT NULL DEFAULT '{}'::jsonb,
    refresh_schedule_id BIGINT REFERENCES job_schedule (id) ON DELETE SET NULL,
    trusted_refresh BOOLEAN NOT NULL DEFAULT FALSE,
    trusted_max_delta_pct SMALLINT NOT NULL DEFAULT 10,
    last_etag TEXT,
    last_modified_header TEXT,
    last_checked_at TIMESTAMPTZ,
    last_succeeded_at TIMESTAMPTZ,
    last_error_code TEXT,
    archived_at TIMESTAMPTZ,
    revision BIGINT NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT curation_source_public_id_unique UNIQUE (public_id),
    CONSTRAINT curation_source_key_unique UNIQUE (source_key),
    CONSTRAINT curation_source_key_format CHECK (source_key ~ '^[a-z0-9][a-z0-9.-]{0,99}$'),
    CONSTRAINT curation_source_name_length CHECK (char_length(btrim(display_name)) BETWEEN 1 AND 500),
    CONSTRAINT curation_source_provenance_known CHECK (
        provenance_kind IN ('editorial', 'commercial', 'community', 'award', 'aggregate', 'personal')
    ),
    CONSTRAINT curation_source_weight_range CHECK (weight_scaled BETWEEN 0 AND 100000),
    CONSTRAINT curation_source_delta_range CHECK (trusted_max_delta_pct BETWEEN 0 AND 100),
    CONSTRAINT curation_source_revision_positive CHECK (revision >= 1)
);

CREATE TABLE curation_extraction_profile (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    profile_key TEXT NOT NULL,
    display_name TEXT NOT NULL,
    configuration JSONB NOT NULL DEFAULT '{}'::jsonb,
    revision BIGINT NOT NULL DEFAULT 1,
    created_by TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT curation_extraction_profile_public_id_unique UNIQUE (public_id),
    CONSTRAINT curation_extraction_profile_key_unique UNIQUE (profile_key),
    CONSTRAINT curation_extraction_profile_key_format CHECK (
        profile_key ~ '^[a-z0-9][a-z0-9.-]{0,99}$'
    ),
    CONSTRAINT curation_extraction_profile_revision_positive CHECK (revision >= 1)
);

CREATE TABLE curation (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    source_id BIGINT NOT NULL REFERENCES curation_source (id) ON DELETE RESTRICT,
    curation_key TEXT NOT NULL,
    title TEXT NOT NULL,
    classification TEXT NOT NULL,
    ordering TEXT NOT NULL,
    ranking_basis TEXT,
    genre TEXT,
    period TEXT,
    market TEXT,
    criteria TEXT,
    description TEXT,
    tags JSONB NOT NULL DEFAULT '[]'::jsonb,
    exclusions JSONB NOT NULL DEFAULT '[]'::jsonb,
    qualification_overrides JSONB NOT NULL DEFAULT '{}'::jsonb,
    scoring_enabled BOOLEAN NOT NULL DEFAULT TRUE,
    weight_scaled INTEGER NOT NULL DEFAULT 10000,
    active_edition_id BIGINT,
    state TEXT NOT NULL DEFAULT 'draft',
    revision BIGINT NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT curation_public_id_unique UNIQUE (public_id),
    CONSTRAINT curation_source_curation_key_unique UNIQUE (source_id, curation_key),
    CONSTRAINT curation_key_format CHECK (curation_key ~ '^[a-z0-9][a-z0-9.-]{0,99}$'),
    CONSTRAINT curation_title_length CHECK (char_length(btrim(title)) BETWEEN 1 AND 500),
    CONSTRAINT curation_ordering_known CHECK (
        ordering IN ('ranked', 'chronological', 'alphabetical', 'unranked', 'custom')
    ),
    CONSTRAINT curation_state_known CHECK (state IN ('draft', 'active', 'archived')),
    CONSTRAINT curation_weight_range CHECK (weight_scaled BETWEEN 0 AND 100000),
    CONSTRAINT curation_revision_positive CHECK (revision >= 1)
);

CREATE TABLE curation_edition (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    curation_id BIGINT NOT NULL REFERENCES curation (id) ON DELETE RESTRICT,
    edition_key TEXT NOT NULL,
    curator TEXT,
    source_url TEXT,
    published_date DATE,
    updated_date DATE,
    content_digest TEXT NOT NULL,
    parser_version TEXT NOT NULL,
    expected_size INTEGER,
    entry_count INTEGER NOT NULL,
    target_count INTEGER NOT NULL,
    is_partial BOOLEAN NOT NULL DEFAULT FALSE,
    published_by TEXT NOT NULL,
    published_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT curation_edition_public_id_unique UNIQUE (public_id),
    CONSTRAINT curation_edition_key_unique UNIQUE (curation_id, edition_key),
    CONSTRAINT curation_edition_id_curation_unique UNIQUE (id, curation_id),
    CONSTRAINT curation_edition_key_format CHECK (edition_key ~ '^[a-z0-9][a-z0-9.-]{0,99}$'),
    CONSTRAINT curation_edition_counts_nonnegative CHECK (
        entry_count >= 0 AND target_count >= 0 AND (expected_size IS NULL OR expected_size > 0)
    ),
    CONSTRAINT curation_edition_partial_targets CHECK (
        is_partial OR expected_size IS NULL OR entry_count = expected_size
    )
);

ALTER TABLE curation
    ADD CONSTRAINT curation_active_edition_fk
    FOREIGN KEY (active_edition_id) REFERENCES curation_edition (id) ON DELETE SET NULL;

CREATE INDEX curation_source_state_idx ON curation (source_id, state);
CREATE INDEX curation_active_edition_idx ON curation (active_edition_id) WHERE active_edition_id IS NOT NULL;

CREATE TABLE curation_entry (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    edition_id BIGINT NOT NULL REFERENCES curation_edition (id) ON DELETE RESTRICT,
    position INTEGER NOT NULL,
    published_rank INTEGER,
    raw_rank_label TEXT,
    tier TEXT,
    printed_artist TEXT NOT NULL,
    printed_release TEXT NOT NULL,
    printed_year SMALLINT,
    raw_excerpt TEXT NOT NULL,
    page_locator TEXT,
    mb_release_group_id UUID,
    mb_release_id UUID,
    mb_artist_id UUID,
    excluded_reason TEXT,
    note TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT curation_entry_public_id_unique UNIQUE (public_id),
    CONSTRAINT curation_entry_position_unique UNIQUE (edition_id, position),
    CONSTRAINT curation_entry_position_positive CHECK (position >= 1),
    CONSTRAINT curation_entry_rank_range CHECK (
        published_rank IS NULL OR published_rank BETWEEN 1 AND 10000000
    ),
    CONSTRAINT curation_entry_printed_lengths CHECK (
        char_length(printed_artist) BETWEEN 1 AND 1000
        AND char_length(printed_release) BETWEEN 1 AND 1000
        AND char_length(raw_excerpt) BETWEEN 1 AND 5000
    )
);

CREATE INDEX curation_entry_edition_rank_idx
    ON curation_entry (edition_id, published_rank, position);

CREATE TABLE curation_reference (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    preferred_artist TEXT NOT NULL,
    artist_key TEXT NOT NULL,
    canonical_artist_id BIGINT REFERENCES artist (id) ON DELETE SET NULL,
    title TEXT NOT NULL,
    title_key TEXT NOT NULL,
    canonical_title_key TEXT NOT NULL,
    original_year SMALLINT,
    release_kind TEXT,
    disambiguation TEXT,
    mb_release_group_id UUID,
    mb_artist_id UUID,
    verified_missing BOOLEAN NOT NULL DEFAULT FALSE,
    retired_at TIMESTAMPTZ,
    revision BIGINT NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT curation_reference_public_id_unique UNIQUE (public_id),
    CONSTRAINT curation_reference_text_lengths CHECK (
        char_length(btrim(preferred_artist)) BETWEEN 1 AND 1000
        AND char_length(btrim(title)) BETWEEN 1 AND 1000
    ),
    CONSTRAINT curation_reference_revision_positive CHECK (revision >= 1)
);

CREATE UNIQUE INDEX curation_reference_group_unique
    ON curation_reference (mb_release_group_id)
    WHERE mb_release_group_id IS NOT NULL AND retired_at IS NULL;
CREATE INDEX curation_reference_artist_idx
    ON curation_reference (canonical_artist_id, title_key) WHERE retired_at IS NULL;
CREATE INDEX curation_reference_title_idx
    ON curation_reference (artist_key, canonical_title_key) WHERE retired_at IS NULL;

CREATE TABLE curation_reference_redirect (
    from_reference_id BIGINT PRIMARY KEY REFERENCES curation_reference (id) ON DELETE RESTRICT,
    to_reference_id BIGINT NOT NULL REFERENCES curation_reference (id) ON DELETE RESTRICT,
    actor TEXT NOT NULL,
    reason TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT curation_reference_redirect_not_self CHECK (from_reference_id <> to_reference_id)
);

CREATE INDEX curation_reference_redirect_target_idx
    ON curation_reference_redirect (to_reference_id);

CREATE TABLE curation_reference_merge (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    from_reference_id BIGINT NOT NULL REFERENCES curation_reference (id) ON DELETE RESTRICT,
    to_reference_id BIGINT NOT NULL REFERENCES curation_reference (id) ON DELETE RESTRICT,
    actor TEXT NOT NULL,
    reason TEXT,
    allocations JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT curation_reference_merge_not_self CHECK (from_reference_id <> to_reference_id)
);

CREATE INDEX curation_reference_merge_from_idx
    ON curation_reference_merge (from_reference_id, created_at);

CREATE TABLE curation_entry_target (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    entry_id BIGINT NOT NULL REFERENCES curation_entry (id) ON DELETE RESTRICT,
    subposition SMALLINT NOT NULL DEFAULT 1,
    reference_id BIGINT NOT NULL REFERENCES curation_reference (id) ON DELETE RESTRICT,
    review_state TEXT NOT NULL,
    confidence_reason TEXT,
    intended_edition_note TEXT,
    decided_by TEXT,
    decided_at TIMESTAMPTZ,
    revision BIGINT NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT curation_entry_target_position_unique UNIQUE (entry_id, subposition),
    CONSTRAINT curation_entry_target_reference_unique UNIQUE (entry_id, reference_id),
    CONSTRAINT curation_entry_target_subposition_positive CHECK (subposition >= 1),
    CONSTRAINT curation_entry_target_state_known CHECK (
        review_state IN ('confirmed', 'auto_linked', 'unresolved', 'ambiguous', 'combined_review', 'excluded')
    ),
    CONSTRAINT curation_entry_target_revision_positive CHECK (revision >= 1)
);

CREATE INDEX curation_entry_target_reference_idx
    ON curation_entry_target (reference_id, review_state);

CREATE TABLE curation_rejected_candidate (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    entry_id BIGINT NOT NULL REFERENCES curation_entry (id) ON DELETE RESTRICT,
    reference_id BIGINT REFERENCES curation_reference (id) ON DELETE SET NULL,
    candidate_key TEXT NOT NULL,
    evidence JSONB NOT NULL DEFAULT '{}'::jsonb,
    decided_by TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT curation_rejected_candidate_unique UNIQUE (entry_id, candidate_key)
);

CREATE TABLE curation_catalog_link (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    reference_id BIGINT NOT NULL REFERENCES curation_reference (id) ON DELETE RESTRICT,
    release_id BIGINT REFERENCES release (id) ON DELETE SET NULL,
    last_release_public_id UUID NOT NULL,
    link_origin TEXT NOT NULL,
    compatibility_state TEXT NOT NULL DEFAULT 'compatible',
    completeness_verified BOOLEAN NOT NULL DEFAULT FALSE,
    policy_revision BIGINT NOT NULL DEFAULT 1,
    decided_by TEXT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT curation_catalog_link_reference_unique UNIQUE (reference_id),
    CONSTRAINT curation_catalog_link_origin_known CHECK (
        link_origin IN ('operator', 'automatic', 'legacy_reference', 'import')
    ),
    CONSTRAINT curation_catalog_link_compatibility_known CHECK (
        compatibility_state IN ('compatible', 'incompatible', 'unavailable', 'stale')
    ),
    CONSTRAINT curation_catalog_link_policy_positive CHECK (policy_revision >= 1)
);

CREATE INDEX curation_catalog_link_release_idx
    ON curation_catalog_link (release_id) WHERE release_id IS NOT NULL;

CREATE TABLE curation_collection_observation (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    curation_id BIGINT NOT NULL REFERENCES curation (id) ON DELETE RESTRICT,
    edition_id BIGINT NOT NULL REFERENCES curation_edition (id) ON DELETE RESTRICT,
    reference_id BIGINT NOT NULL REFERENCES curation_reference (id) ON DELETE RESTRICT,
    state TEXT NOT NULL,
    cause TEXT,
    qualifying_link_id BIGINT REFERENCES curation_catalog_link (id) ON DELETE SET NULL,
    evidence JSONB NOT NULL DEFAULT '{}'::jsonb,
    observed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT curation_collection_observation_unique UNIQUE (curation_id, edition_id, reference_id),
    CONSTRAINT curation_collection_observation_state_known CHECK (
        state IN ('in_library', 'partial', 'missing', 'unavailable', 'unresolved', 'ambiguous')
    )
);

CREATE INDEX curation_collection_observation_state_idx
    ON curation_collection_observation (curation_id, state);
CREATE INDEX curation_collection_observation_reference_idx
    ON curation_collection_observation (reference_id, state);

CREATE TABLE curation_preference (
    reference_id BIGINT PRIMARY KEY REFERENCES curation_reference (id) ON DELETE RESTRICT,
    preference TEXT NOT NULL DEFAULT 'neutral',
    reason TEXT,
    actor TEXT NOT NULL,
    fulfilled_at TIMESTAMPTZ,
    revision BIGINT NOT NULL DEFAULT 1,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT curation_preference_known CHECK (preference IN ('neutral', 'wanted', 'ignored')),
    CONSTRAINT curation_preference_revision_positive CHECK (revision >= 1)
);

CREATE TABLE curation_fulfillment_event (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    reference_id BIGINT NOT NULL REFERENCES curation_reference (id) ON DELETE RESTRICT,
    curation_id BIGINT REFERENCES curation (id) ON DELETE SET NULL,
    edition_id BIGINT REFERENCES curation_edition (id) ON DELETE SET NULL,
    event_kind TEXT NOT NULL,
    cause TEXT,
    actor TEXT,
    dedupe_key TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT curation_fulfillment_event_kind_known CHECK (
        event_kind IN ('acquired', 'lost', 'wanted_fulfilled', 'completed_curation',
                       'edition_switch', 'mapping_change', 'policy_change')
    )
);

CREATE UNIQUE INDEX curation_fulfillment_event_dedupe_unique
    ON curation_fulfillment_event (dedupe_key) WHERE dedupe_key IS NOT NULL;
CREATE INDEX curation_fulfillment_event_reference_idx
    ON curation_fulfillment_event (reference_id, created_at DESC);

CREATE TABLE curation_daily_progress (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    curation_id BIGINT NOT NULL REFERENCES curation (id) ON DELETE RESTRICT,
    edition_id BIGINT NOT NULL REFERENCES curation_edition (id) ON DELETE RESTRICT,
    day DATE NOT NULL,
    target_count INTEGER NOT NULL DEFAULT 0,
    available_count INTEGER NOT NULL DEFAULT 0,
    partial_count INTEGER NOT NULL DEFAULT 0,
    missing_count INTEGER NOT NULL DEFAULT 0,
    unavailable_count INTEGER NOT NULL DEFAULT 0,
    wanted_count INTEGER NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT curation_daily_progress_unique UNIQUE (curation_id, edition_id, day),
    CONSTRAINT curation_daily_progress_counts_nonnegative CHECK (
        target_count >= 0 AND available_count >= 0 AND partial_count >= 0
        AND missing_count >= 0 AND unavailable_count >= 0 AND wanted_count >= 0
    )
);

CREATE TABLE curation_saved_view (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    account_id BIGINT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    surface TEXT NOT NULL,
    definition JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT curation_saved_view_public_id_unique UNIQUE (public_id),
    CONSTRAINT curation_saved_view_name_unique UNIQUE (account_id, surface, name),
    CONSTRAINT curation_saved_view_name_length CHECK (char_length(btrim(name)) BETWEEN 1 AND 200),
    CONSTRAINT curation_saved_view_surface_length CHECK (char_length(btrim(surface)) BETWEEN 1 AND 100)
);

CREATE TABLE curation_import_run (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    source_id BIGINT REFERENCES curation_source (id) ON DELETE SET NULL,
    curation_id BIGINT REFERENCES curation (id) ON DELETE SET NULL,
    prior_edition_id BIGINT REFERENCES curation_edition (id) ON DELETE SET NULL,
    input_kind TEXT NOT NULL,
    input_url TEXT,
    input_name TEXT,
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    status TEXT NOT NULL DEFAULT 'staged',
    parser_version TEXT NOT NULL,
    content_digest TEXT,
    draft_revision BIGINT NOT NULL DEFAULT 1,
    diagnostics JSONB NOT NULL DEFAULT '[]'::jsonb,
    page_manifest JSONB NOT NULL DEFAULT '[]'::jsonb,
    requested_by TEXT NOT NULL,
    job_id BIGINT REFERENCES job (id) ON DELETE SET NULL,
    error_code TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    completed_at TIMESTAMPTZ,
    CONSTRAINT curation_import_public_id_unique UNIQUE (public_id),
    CONSTRAINT curation_import_kind_known CHECK (
        input_kind IN ('url', 'paste', 'manual', 'json', 'csv', 'tsv', 'html', 'markdown', 'xlsx')
    ),
    CONSTRAINT curation_import_status_known CHECK (
        status IN ('staged', 'reviewing', 'ready', 'applying', 'published', 'failed', 'cancelled', 'expired')
    ),
    CONSTRAINT curation_import_revision_positive CHECK (draft_revision >= 1)
);

CREATE INDEX curation_import_status_idx
    ON curation_import_run (status, created_at);

CREATE TABLE curation_import_row (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    import_id BIGINT NOT NULL REFERENCES curation_import_run (id) ON DELETE CASCADE,
    line_number INTEGER NOT NULL,
    source_position INTEGER,
    source_rank INTEGER,
    raw_rank_label TEXT,
    tier TEXT,
    printed_artist TEXT NOT NULL DEFAULT '',
    printed_release TEXT NOT NULL DEFAULT '',
    printed_year SMALLINT,
    raw_excerpt TEXT NOT NULL DEFAULT '',
    page_locator TEXT,
    note TEXT,
    mb_release_group_id UUID,
    mb_release_id UUID,
    mb_artist_id UUID,
    diagnostic TEXT,
    excluded_reason TEXT,
    targets JSONB NOT NULL DEFAULT '[]'::jsonb,
    included BOOLEAN NOT NULL DEFAULT TRUE,
    revision BIGINT NOT NULL DEFAULT 1,
    CONSTRAINT curation_import_row_line_unique UNIQUE (import_id, line_number),
    CONSTRAINT curation_import_row_line_positive CHECK (line_number >= 1),
    CONSTRAINT curation_import_row_revision_positive CHECK (revision >= 1)
);

CREATE INDEX curation_import_row_order_idx
    ON curation_import_row (import_id, source_position, line_number);

CREATE TABLE curation_score_generation (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    status TEXT NOT NULL DEFAULT 'building',
    profile_version TEXT NOT NULL,
    input_version TEXT NOT NULL,
    previous_generation_id BIGINT REFERENCES curation_score_generation (id) ON DELETE SET NULL,
    diagnostics JSONB NOT NULL DEFAULT '[]'::jsonb,
    requested_by TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    activated_at TIMESTAMPTZ,
    finished_at TIMESTAMPTZ,
    error_code TEXT,
    CONSTRAINT curation_score_generation_public_id_unique UNIQUE (public_id),
    CONSTRAINT curation_score_generation_status_known CHECK (
        status IN ('building', 'active', 'superseded', 'failed')
    )
);

CREATE UNIQUE INDEX curation_score_generation_active_unique
    ON curation_score_generation (status) WHERE status = 'active';
CREATE INDEX curation_score_generation_status_idx
    ON curation_score_generation (status, created_at DESC);

CREATE TABLE curation_contribution (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    generation_id BIGINT NOT NULL REFERENCES curation_score_generation (id) ON DELETE CASCADE,
    curation_id BIGINT NOT NULL REFERENCES curation (id) ON DELETE RESTRICT,
    reference_id BIGINT NOT NULL REFERENCES curation_reference (id) ON DELETE RESTRICT,
    entry_id BIGINT REFERENCES curation_entry (id) ON DELETE SET NULL,
    eligible_rank INTEGER,
    edition_target_count INTEGER NOT NULL DEFAULT 1,
    source_id BIGINT NOT NULL REFERENCES curation_source (id) ON DELETE RESTRICT,
    curation_weight_scaled INTEGER NOT NULL,
    source_weight_scaled INTEGER NOT NULL,
    score_micros BIGINT NOT NULL DEFAULT 0,
    inclusion_state TEXT NOT NULL DEFAULT 'scored',
    reason TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT curation_contribution_unique UNIQUE (generation_id, curation_id, reference_id),
    CONSTRAINT curation_contribution_rank_range CHECK (
        eligible_rank IS NULL OR eligible_rank BETWEEN 1 AND 10000000
    ),
    CONSTRAINT curation_contribution_weights_range CHECK (
        curation_weight_scaled BETWEEN 0 AND 100000 AND source_weight_scaled BETWEEN 0 AND 100000
    ),
    CONSTRAINT curation_contribution_score_nonnegative CHECK (score_micros >= 0),
    CONSTRAINT curation_contribution_state_known CHECK (
        inclusion_state IN ('scored', 'tracking_only', 'excluded')
    ),
    CONSTRAINT curation_contribution_target_positive CHECK (edition_target_count >= 1)
);

CREATE INDEX curation_contribution_selected_rank_idx
    ON curation_contribution (generation_id, curation_id, reference_id)
    INCLUDE (score_micros, eligible_rank, source_id)
    WHERE inclusion_state = 'scored' AND score_micros > 0;

CREATE INDEX curation_contribution_reference_idx
    ON curation_contribution (generation_id, reference_id);

CREATE TABLE curation_global_summary (
    generation_id BIGINT NOT NULL REFERENCES curation_score_generation (id) ON DELETE CASCADE,
    reference_id BIGINT NOT NULL REFERENCES curation_reference (id) ON DELETE RESTRICT,
    score_micros BIGINT NOT NULL,
    rank INTEGER,
    curation_count INTEGER NOT NULL,
    scoring_count INTEGER NOT NULL,
    publisher_count INTEGER NOT NULL,
    first_places INTEGER NOT NULL DEFAULT 0,
    top_ten_count INTEGER NOT NULL DEFAULT 0,
    best_rank INTEGER,
    PRIMARY KEY (generation_id, reference_id),
    CONSTRAINT curation_global_summary_score_nonnegative CHECK (score_micros >= 0),
    CONSTRAINT curation_global_summary_rank_positive CHECK (rank IS NULL OR rank >= 1),
    CONSTRAINT curation_global_summary_counts_nonnegative CHECK (
        curation_count >= 0 AND scoring_count >= 0 AND publisher_count >= 0
        AND first_places >= 0 AND top_ten_count >= 0
    ),
    CONSTRAINT curation_global_summary_best_rank_range CHECK (
        best_rank IS NULL OR best_rank BETWEEN 1 AND 10000000
    )
);

CREATE INDEX curation_global_summary_rank_idx
    ON curation_global_summary (generation_id, score_micros DESC, reference_id);

CREATE TABLE curation_reconcile_watermark (
    id SMALLINT PRIMARY KEY,
    watermark BIGINT NOT NULL DEFAULT 0,
    requested_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    processed_at TIMESTAMPTZ,
    revision BIGINT NOT NULL DEFAULT 1,
    CONSTRAINT curation_reconcile_watermark_single CHECK (id = 1),
    CONSTRAINT curation_reconcile_watermark_revision_positive CHECK (revision >= 1)
);

INSERT INTO curation_reconcile_watermark (id) VALUES (1) ON CONFLICT (id) DO NOTHING;

CREATE TABLE qualification_policy (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    scope_kind TEXT NOT NULL DEFAULT 'instance',
    scope_id BIGINT NOT NULL DEFAULT 0,
    policy JSONB NOT NULL DEFAULT '{}'::jsonb,
    revision BIGINT NOT NULL DEFAULT 1,
    updated_by TEXT NOT NULL DEFAULT 'system',
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT qualification_policy_scope_unique UNIQUE (scope_kind, scope_id),
    CONSTRAINT qualification_policy_scope_known CHECK (scope_kind IN ('instance', 'source', 'curation')),
    CONSTRAINT qualification_policy_scope_shape CHECK (
        (scope_kind = 'instance' AND scope_id = 0)
        OR (scope_kind <> 'instance' AND scope_id > 0)
    ),
    CONSTRAINT qualification_policy_revision_positive CHECK (revision >= 1)
);

INSERT INTO qualification_policy (scope_kind, scope_id)
VALUES ('instance', 0) ON CONFLICT (scope_kind, scope_id) DO NOTHING;

-- Register the Curation job kinds in the existing durable scheduler.
ALTER TABLE job DROP CONSTRAINT job_kind_known;
ALTER TABLE job ADD CONSTRAINT job_kind_known CHECK (
    kind IN ('ingest', 'auto_ingest', 'drop_janitor', 'probe', 'normalize',
             'reconcile', 'publish', 'import_state', 'reassess', 'cleanup', 'report',
             'review_reconcile', 'artwork_search', 'musicbrainz_sync',
             'curation_import', 'curation_reconcile', 'curation_refresh_check')
);

ALTER TABLE job_type_control DROP CONSTRAINT job_type_control_kind_known;
ALTER TABLE job_type_control ADD CONSTRAINT job_type_control_kind_known CHECK (
    kind IN ('ingest', 'auto_ingest', 'drop_janitor', 'probe', 'normalize',
             'reconcile', 'publish', 'import_state', 'reassess', 'cleanup', 'report',
             'review_reconcile', 'artwork_search', 'musicbrainz_sync',
             'curation_import', 'curation_reconcile', 'curation_refresh_check')
);

INSERT INTO job_type_control (kind, max_running, timeout_ms, batch_size)
VALUES
    ('curation_import', 1, 600000, 1),
    ('curation_reconcile', 1, 600000, 1),
    ('curation_refresh_check', 1, 240000, 1)
ON CONFLICT (kind) DO NOTHING;

ALTER TABLE job_schedule DROP CONSTRAINT job_schedule_kind_known;
ALTER TABLE job_schedule ADD CONSTRAINT job_schedule_kind_known CHECK (
    kind IN ('ingest', 'auto_ingest', 'drop_janitor', 'probe', 'normalize',
             'reconcile', 'publish', 'import_state', 'reassess', 'cleanup', 'report',
             'review_reconcile', 'artwork_search', 'musicbrainz_sync',
             'curation_import', 'curation_reconcile', 'curation_refresh_check')
);

-- Curator cover overrides use the existing filesystem-backed artwork subsystem.
ALTER TABLE artwork DROP CONSTRAINT artwork_owner_kind_known;
ALTER TABLE artwork ADD CONSTRAINT artwork_owner_kind_known
    CHECK (owner_kind IN ('artist', 'release', 'track', 'playlist', 'account', 'curation'));

CREATE INDEX curation_source_refresh_due_idx
    ON curation_source (trusted_refresh, last_checked_at) WHERE archived_at IS NULL;
CREATE INDEX curation_evolution_lookup_idx
    ON curation (source_id, curation_key, state);
CREATE INDEX curation_entry_evolution_idx
    ON curation_entry (edition_id, position, published_rank);
CREATE INDEX curation_reference_merge_target_idx
    ON curation_reference_merge (to_reference_id, created_at);
CREATE INDEX curation_rejected_candidate_entry_idx
    ON curation_rejected_candidate (entry_id, created_at);
