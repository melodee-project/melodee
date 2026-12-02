-- S4-03/C4 — User-state portability: preview plans, bounded apply, unresolved
-- review and historical summaries.
--
-- A plan is an immutable digest-bound snapshot of intended changes. Items are
-- bounded rows; apply advances a cursor in batches so a large import is resumable
-- and can run through the durable ImportState job. Only texts and references are
-- stored; no binary data and no private historical document is retained.
--
-- Historical cumulative summaries are a different fact from dated listening
-- events: they are kept in their own table and never expanded into synthetic
-- events or added to per-event play counts.

CREATE TABLE user_state_import (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    account_id BIGINT NOT NULL REFERENCES account (id),
    created_by TEXT NOT NULL,
    source_namespace TEXT NOT NULL,
    source_instance TEXT NOT NULL,
    schema_version TEXT NOT NULL,
    content_digest TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'preview',
    item_count INTEGER NOT NULL DEFAULT 0,
    applied_count INTEGER NOT NULL DEFAULT 0,
    conflict_count INTEGER NOT NULL DEFAULT 0,
    unresolved_count INTEGER NOT NULL DEFAULT 0,
    cursor_ordinal INTEGER NOT NULL DEFAULT 0,
    plan_revision BIGINT NOT NULL DEFAULT 1,
    idempotency_key TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    applied_at TIMESTAMPTZ,
    CONSTRAINT user_state_import_public_id_unique UNIQUE (public_id),
    CONSTRAINT user_state_import_status_known CHECK (status IN ('preview', 'applied', 'failed')),
    CONSTRAINT user_state_import_digest_shape CHECK (content_digest ~ '^[0-9a-f]{64}$'),
    CONSTRAINT user_state_import_revision_positive CHECK (plan_revision >= 1),
    CONSTRAINT user_state_import_cursor_nonnegative CHECK (cursor_ordinal >= 0),
    CONSTRAINT user_state_import_items_nonnegative CHECK (item_count >= 0),
    CONSTRAINT user_state_import_applied_nonnegative CHECK (applied_count >= 0),
    CONSTRAINT user_state_import_source_length CHECK (
        char_length(btrim(source_namespace)) BETWEEN 1 AND 200
        AND char_length(btrim(source_instance)) BETWEEN 1 AND 200
        AND char_length(btrim(schema_version)) BETWEEN 1 AND 40
    ),
    CONSTRAINT user_state_import_idempotency_length CHECK (
        idempotency_key IS NULL OR char_length(idempotency_key) BETWEEN 1 AND 200
    ),
    CONSTRAINT user_state_import_applied_has_time CHECK (
        status <> 'applied' OR applied_at IS NOT NULL
    )
);

CREATE UNIQUE INDEX user_state_import_idempotency
    ON user_state_import (account_id, idempotency_key) WHERE idempotency_key IS NOT NULL;
CREATE INDEX user_state_import_account_idx ON user_state_import (account_id, id);

CREATE TABLE user_state_import_item (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    plan_id BIGINT NOT NULL REFERENCES user_state_import (id),
    ordinal INTEGER NOT NULL,
    kind TEXT NOT NULL,
    source_ref TEXT,
    decision TEXT NOT NULL,
    target_track_id BIGINT REFERENCES track (id),
    detail TEXT,
    payload TEXT NOT NULL,
    CONSTRAINT user_state_import_item_ordinal_unique UNIQUE (plan_id, ordinal),
    CONSTRAINT user_state_import_item_kind_known CHECK (
        kind IN ('favorite', 'rating', 'dislike', 'history_event', 'history_summary',
                 'playlist', 'preference')
    ),
    CONSTRAINT user_state_import_item_decision_known CHECK (
        decision IN ('apply', 'applied', 'skip_newer', 'conflict', 'unresolved', 'skipped')
    ),
    CONSTRAINT user_state_import_item_payload_size CHECK (octet_length(payload) <= 4000),
    CONSTRAINT user_state_import_item_detail_size CHECK (
        detail IS NULL OR char_length(detail) <= 500
    ),
    CONSTRAINT user_state_import_item_ref_size CHECK (
        source_ref IS NULL OR char_length(source_ref) <= 300
    )
);

CREATE INDEX user_state_import_item_pending_idx
    ON user_state_import_item (plan_id, ordinal) WHERE decision = 'apply';

CREATE TABLE user_state_unresolved (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    account_id BIGINT NOT NULL REFERENCES account (id),
    source_namespace TEXT NOT NULL,
    source_instance TEXT NOT NULL,
    legacy_ref TEXT NOT NULL,
    hints TEXT,
    last_plan_id BIGINT REFERENCES user_state_import (id),
    first_seen_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    resolved_track_id BIGINT REFERENCES track (id),
    resolved_at TIMESTAMPTZ,
    CONSTRAINT user_state_unresolved_public_id_unique UNIQUE (public_id),
    CONSTRAINT user_state_unresolved_unique UNIQUE (
        account_id, source_namespace, source_instance, legacy_ref
    ),
    CONSTRAINT user_state_unresolved_ref_length CHECK (
        char_length(btrim(legacy_ref)) BETWEEN 1 AND 300
    ),
    CONSTRAINT user_state_unresolved_hints_size CHECK (
        hints IS NULL OR octet_length(hints) <= 2000
    )
);

CREATE INDEX user_state_unresolved_account_idx
    ON user_state_unresolved (account_id, resolved_at);

CREATE TABLE user_state_playlist_map (
    account_id BIGINT NOT NULL REFERENCES account (id),
    source_namespace TEXT NOT NULL,
    source_instance TEXT NOT NULL,
    source_playlist_ref TEXT NOT NULL,
    playlist_public_id UUID NOT NULL,
    imported_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (account_id, source_namespace, source_instance, source_playlist_ref)
);

CREATE TABLE historical_play_summary (
    account_id BIGINT NOT NULL REFERENCES account (id),
    track_id BIGINT NOT NULL REFERENCES track (id),
    source_namespace TEXT NOT NULL,
    source_instance TEXT NOT NULL,
    play_count BIGINT NOT NULL,
    played_ms BIGINT NOT NULL DEFAULT 0,
    last_played_at TIMESTAMPTZ,
    imported_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (account_id, track_id, source_namespace, source_instance),
    CONSTRAINT historical_play_summary_counts_nonnegative CHECK (
        play_count >= 0 AND played_ms >= 0
    )
);

CREATE INDEX historical_play_summary_track_idx ON historical_play_summary (track_id);
