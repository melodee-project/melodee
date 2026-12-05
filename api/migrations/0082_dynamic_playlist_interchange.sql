-- DP-05 — Dynamic playlist definition interchange.
--
-- Import plans are disposable, bounded and normalized metadata. No uploaded
-- bytes, browser paths or private export payloads are stored. Source mappings
-- persist independently of plans and retain a retired target as a tombstone so a
-- later import cannot silently resurrect it. Receipts make apply idempotent.

CREATE TABLE dynamic_playlist_import_plan (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    account_id BIGINT NOT NULL REFERENCES account (id),
    destination_scope TEXT NOT NULL,
    mode TEXT NOT NULL,
    source_namespace TEXT NOT NULL,
    source_instance TEXT NOT NULL,
    source_reference TEXT,
    target_playlist_id BIGINT REFERENCES playlist (id),
    expected_revision BIGINT,
    normalized_title TEXT NOT NULL,
    normalized_description TEXT,
    normalized_visibility TEXT NOT NULL,
    normalized_is_active BOOLEAN NOT NULL,
    normalized_mql_version TEXT NOT NULL,
    normalized_mql_query TEXT NOT NULL,
    normalized_result_order TEXT NOT NULL,
    normalized_result_max_tracks INTEGER NOT NULL,
    semantic_digest TEXT NOT NULL,
    warnings TEXT NOT NULL DEFAULT '',
    required_acknowledgements TEXT NOT NULL DEFAULT '',
    decision TEXT NOT NULL,
    can_apply BOOLEAN NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    applied_at TIMESTAMPTZ,
    applied_target_public_id UUID,
    applied_revision BIGINT,
    CONSTRAINT dynamic_playlist_import_plan_public_id_unique UNIQUE (public_id),
    CONSTRAINT dynamic_playlist_import_plan_scope_known CHECK (
        destination_scope IN ('personal', 'catalog')
    ),
    CONSTRAINT dynamic_playlist_import_plan_mode_known CHECK (
        mode IN ('create', 'replace', 'copy')
    ),
    CONSTRAINT dynamic_playlist_import_plan_visibility_known CHECK (
        normalized_visibility IN ('private', 'public')
    ),
    CONSTRAINT dynamic_playlist_import_plan_order_known CHECK (normalized_result_order IN (
        'title_asc', 'title_desc', 'random', 'play_count_desc',
        'last_played_desc', 'rating_desc'
    )),
    CONSTRAINT dynamic_playlist_import_plan_max_tracks_range
        CHECK (normalized_result_max_tracks BETWEEN 1 AND 1000),
    CONSTRAINT dynamic_playlist_import_plan_digest_shape
        CHECK (semantic_digest ~ '^[0-9a-f]{64}$'),
    CONSTRAINT dynamic_playlist_import_plan_expiry_after_creation
        CHECK (expires_at > created_at),
    CONSTRAINT dynamic_playlist_import_plan_decision_known CHECK (
        decision IN ('create', 'noop', 'conflict', 'replace', 'copy')
    ),
    CONSTRAINT dynamic_playlist_import_plan_source_length CHECK (
        char_length(btrim(source_namespace)) BETWEEN 1 AND 200
        AND char_length(btrim(source_instance)) BETWEEN 1 AND 200
    )
);

CREATE INDEX dynamic_playlist_import_plan_account_expiry_idx
    ON dynamic_playlist_import_plan (account_id, expires_at);
CREATE INDEX dynamic_playlist_import_plan_expiry_idx
    ON dynamic_playlist_import_plan (expires_at);

CREATE TABLE dynamic_playlist_source_map (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    scope_key TEXT NOT NULL,
    source_namespace TEXT NOT NULL,
    source_instance TEXT NOT NULL,
    source_reference TEXT NOT NULL,
    target_public_id UUID NOT NULL,
    applied_definition_digest TEXT NOT NULL,
    retired_tombstone BOOLEAN NOT NULL DEFAULT false,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT dynamic_playlist_source_map_unique
        UNIQUE (scope_key, source_namespace, source_instance, source_reference),
    CONSTRAINT dynamic_playlist_source_map_scope_length CHECK (
        char_length(btrim(scope_key)) BETWEEN 1 AND 200
    ),
    CONSTRAINT dynamic_playlist_source_map_source_length CHECK (
        char_length(btrim(source_namespace)) BETWEEN 1 AND 200
        AND char_length(btrim(source_instance)) BETWEEN 1 AND 200
        AND char_length(btrim(source_reference)) BETWEEN 1 AND 200
    ),
    CONSTRAINT dynamic_playlist_source_map_digest_shape
        CHECK (applied_definition_digest ~ '^[0-9a-f]{64}$')
);

CREATE INDEX dynamic_playlist_source_map_target_idx
    ON dynamic_playlist_source_map (target_public_id);

CREATE TABLE playlist_definition_receipt (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    actor_account_id BIGINT NOT NULL REFERENCES account (id),
    operation TEXT NOT NULL,
    idempotency_key TEXT NOT NULL,
    semantic_digest TEXT NOT NULL,
    result_public_id UUID NOT NULL,
    applied_revision BIGINT NOT NULL,
    acknowledgement_codes TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at TIMESTAMPTZ NOT NULL,
    CONSTRAINT playlist_definition_receipt_unique
        UNIQUE (actor_account_id, operation, idempotency_key),
    CONSTRAINT playlist_definition_receipt_digest_shape
        CHECK (semantic_digest ~ '^[0-9a-f]{64}$'),
    CONSTRAINT playlist_definition_receipt_revision_positive CHECK (applied_revision >= 1),
    CONSTRAINT playlist_definition_receipt_key_length CHECK (
        char_length(idempotency_key) BETWEEN 1 AND 200
    )
);

CREATE INDEX playlist_definition_receipt_expiry_idx
    ON playlist_definition_receipt (expires_at);
