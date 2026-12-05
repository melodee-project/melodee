-- DP-03 — Materialized bounded playlist evaluation sessions.
--
-- Scalar metadata only: no serialized payloads, uploaded documents or binary
-- columns. Membership is an ordered list of occurrence rows; the occurrence UUID
-- is never the Track UUID. A draft evaluation stores its normalized digest and
-- management scope so later reads can recheck authority after capability
-- revocation. `playlist_evaluation_budget` is a singleton admission row; it is
-- locked only for the short reservation transaction, never while MQL executes.

CREATE TABLE playlist_evaluation (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    account_id BIGINT NOT NULL REFERENCES account (id),
    playlist_id BIGINT REFERENCES playlist (id),
    saved_revision BIGINT,
    draft_digest TEXT,
    draft_scope TEXT,
    mql_version TEXT NOT NULL,
    order_key TEXT NOT NULL,
    max_tracks INTEGER NOT NULL,
    selection_mode TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'building',
    created_at TIMESTAMPTZ NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    ready_at TIMESTAMPTZ,
    privacy_epoch BIGINT,
    result_count INTEGER,
    has_more_matches BOOLEAN,
    known_duration_ms BIGINT,
    unknown_duration_count INTEGER,
    request_digest TEXT NOT NULL,
    idempotency_key TEXT,
    random_seed TEXT,
    invalidated_reason TEXT,
    fail_reason TEXT,
    CONSTRAINT playlist_evaluation_public_id_unique UNIQUE (public_id),
    CONSTRAINT playlist_evaluation_source_exactly_one CHECK (
        (playlist_id IS NOT NULL AND saved_revision IS NOT NULL AND draft_digest IS NULL)
        OR (playlist_id IS NULL AND saved_revision IS NULL AND draft_digest IS NOT NULL)
    ),
    CONSTRAINT playlist_evaluation_draft_scope_known CHECK (
        draft_scope IS NULL OR draft_scope IN ('personal', 'catalog')
    ),
    CONSTRAINT playlist_evaluation_version_known CHECK (mql_version = 'mql/1'),
    CONSTRAINT playlist_evaluation_order_known CHECK (order_key IN (
        'title_asc', 'title_desc', 'random', 'play_count_desc',
        'last_played_desc', 'rating_desc'
    )),
    CONSTRAINT playlist_evaluation_max_tracks_range CHECK (max_tracks BETWEEN 1 AND 1000),
    CONSTRAINT playlist_evaluation_mode_known CHECK (
        selection_mode IN ('explicit', 'automatic')
    ),
    CONSTRAINT playlist_evaluation_state_known CHECK (
        state IN ('building', 'ready', 'failed')
    ),
    CONSTRAINT playlist_evaluation_expiry_after_creation CHECK (expires_at > created_at),
    CONSTRAINT playlist_evaluation_result_count_range CHECK (
        result_count IS NULL OR result_count BETWEEN 0 AND 1000
    ),
    CONSTRAINT playlist_evaluation_saved_revision_positive CHECK (
        saved_revision IS NULL OR saved_revision >= 1
    ),
    CONSTRAINT playlist_evaluation_digest_shape CHECK (
        draft_digest IS NULL OR draft_digest ~ '^[0-9a-f]{64}$'
    ),
    CONSTRAINT playlist_evaluation_request_digest_shape
        CHECK (request_digest ~ '^[0-9a-f]{64}$'),
    CONSTRAINT playlist_evaluation_known_duration_nonnegative CHECK (
        known_duration_ms IS NULL OR known_duration_ms >= 0
    ),
    CONSTRAINT playlist_evaluation_unknown_duration_nonnegative CHECK (
        unknown_duration_count IS NULL OR unknown_duration_count >= 0
    ),
    CONSTRAINT playlist_evaluation_seed_length CHECK (
        random_seed IS NULL OR char_length(random_seed) BETWEEN 1 AND 200
    ),
    CONSTRAINT playlist_evaluation_error_code_length CHECK (
        invalidated_reason IS NULL OR char_length(invalidated_reason) BETWEEN 1 AND 100
    ),
    CONSTRAINT playlist_evaluation_fail_reason_length CHECK (
        fail_reason IS NULL OR char_length(fail_reason) BETWEEN 1 AND 100
    )
);

CREATE UNIQUE INDEX playlist_evaluation_account_key_unique
    ON playlist_evaluation (account_id, idempotency_key)
    WHERE idempotency_key IS NOT NULL;
CREATE INDEX playlist_evaluation_account_expiry_idx
    ON playlist_evaluation (account_id, expires_at);
CREATE INDEX playlist_evaluation_source_idx
    ON playlist_evaluation (playlist_id, saved_revision);
CREATE INDEX playlist_evaluation_expiry_state_idx
    ON playlist_evaluation (expires_at, state);

CREATE TABLE playlist_evaluation_item (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    evaluation_id BIGINT NOT NULL REFERENCES playlist_evaluation (id) ON DELETE CASCADE,
    public_id UUID NOT NULL,
    ordinal INTEGER NOT NULL,
    track_id BIGINT REFERENCES track (id),
    track_public_id UUID NOT NULL,
    captured_title TEXT NOT NULL,
    captured_duration_ms BIGINT,
    CONSTRAINT playlist_evaluation_item_public_id_unique UNIQUE (public_id),
    CONSTRAINT playlist_evaluation_item_ordinal_positive CHECK (ordinal >= 1),
    CONSTRAINT playlist_evaluation_item_title_length CHECK (
        char_length(captured_title) BETWEEN 1 AND 2000
    ),
    CONSTRAINT playlist_evaluation_item_duration_nonnegative CHECK (
        captured_duration_ms IS NULL OR captured_duration_ms >= 0
    ),
    CONSTRAINT playlist_evaluation_item_ordinal_unique UNIQUE (evaluation_id, ordinal),
    CONSTRAINT playlist_evaluation_item_track_unique
        UNIQUE (evaluation_id, track_public_id)
);

CREATE INDEX playlist_evaluation_item_evaluation_idx
    ON playlist_evaluation_item (evaluation_id, ordinal);

-- Short admission lock only. The row is never held while MQL executes.
CREATE TABLE playlist_evaluation_budget (
    id SMALLINT PRIMARY KEY,
    revision BIGINT NOT NULL DEFAULT 0,
    CONSTRAINT playlist_evaluation_budget_singleton CHECK (id = 1)
);

INSERT INTO playlist_evaluation_budget (id, revision) VALUES (1, 0);

-- Compatibility adapters reuse one evaluation per account/source/mode instead of
-- starting a second independently shuffled sequence.
CREATE TABLE playlist_compat_binding (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    account_id BIGINT NOT NULL REFERENCES account (id),
    playlist_id BIGINT NOT NULL REFERENCES playlist (id),
    selection_mode TEXT NOT NULL,
    evaluation_id BIGINT NOT NULL REFERENCES playlist_evaluation (id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT playlist_compat_binding_mode_known CHECK (
        selection_mode IN ('explicit', 'automatic')
    ),
    CONSTRAINT playlist_compat_binding_unique
        UNIQUE (account_id, playlist_id, selection_mode)
);

CREATE INDEX playlist_compat_binding_evaluation_idx
    ON playlist_compat_binding (evaluation_id);
