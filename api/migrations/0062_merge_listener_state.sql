-- DATA-01 — Extend the reversible Track merge journal to every listener-state
-- relationship that follows canonical identity.
--
-- The original merge (0009) journaled memberships, assets, credits, favorites
-- and (from 0052) playlist occurrences. Ratings, dislikes, genres, historical
-- summaries and editorial locks were added later and silently stayed attached to
-- the retired identity. These tables journal each move/reconciliation so a
-- supported split restores the exact pre-merge state.
--
-- Rows are scalar metadata only; no binary column is introduced. The journal is
-- bounded by the merge window because `track_merge` is retained for audit; the
-- merge reference itself remains the ownership record.

ALTER TABLE track_merge_reference DROP CONSTRAINT track_merge_reference_kind_known;
ALTER TABLE track_merge_reference ADD CONSTRAINT track_merge_reference_kind_known CHECK (
    kind IN (
        'membership', 'asset', 'credit', 'listening_event', 'playlist_entry',
        'field_lock', 'asset_lock', 'import_item', 'unresolved_reference'
    )
);

-- One row per source Track rating. `moved` is true when the canonical row moved
-- to the survivor; false when the survivor already rated the Track and the
-- survivor's value wins while the source value is preserved for reversal.
CREATE TABLE track_merge_rating (
    merge_id BIGINT NOT NULL REFERENCES track_merge (id),
    account_id BIGINT NOT NULL REFERENCES account (id),
    rating SMALLINT NOT NULL,
    rated_at TIMESTAMPTZ NOT NULL,
    source TEXT NOT NULL,
    moved BOOLEAN NOT NULL,
    CONSTRAINT track_merge_rating_primary_key PRIMARY KEY (merge_id, account_id),
    CONSTRAINT track_merge_rating_range CHECK (rating BETWEEN 1 AND 5)
);

CREATE TABLE track_merge_dislike (
    merge_id BIGINT NOT NULL REFERENCES track_merge (id),
    account_id BIGINT NOT NULL REFERENCES account (id),
    disliked_at TIMESTAMPTZ NOT NULL,
    source TEXT NOT NULL,
    moved BOOLEAN NOT NULL,
    CONSTRAINT track_merge_dislike_primary_key PRIMARY KEY (merge_id, account_id)
);

-- Genre assignments are deduplicated on merge. A dropped source assignment keeps
-- its provenance so a split restores the original source/assignment instant.
CREATE TABLE track_merge_genre (
    merge_id BIGINT NOT NULL REFERENCES track_merge (id),
    genre_id BIGINT NOT NULL REFERENCES genre (id),
    source TEXT NOT NULL,
    assigned_at TIMESTAMPTZ NOT NULL,
    moved BOOLEAN NOT NULL,
    CONSTRAINT track_merge_genre_primary_key PRIMARY KEY (merge_id, genre_id)
);

-- Historical cumulative summaries are a distinct fact from dated listening
-- events. When both Tracks have a summary for the same account/source key the
-- counts are added (never converted into synthetic events); the survivor's
-- pre-merge values are journaled so a split restores them exactly.
CREATE TABLE track_merge_history_summary (
    merge_id BIGINT NOT NULL REFERENCES track_merge (id),
    account_id BIGINT NOT NULL REFERENCES account (id),
    source_namespace TEXT NOT NULL,
    source_instance TEXT NOT NULL,
    source_play_count BIGINT NOT NULL,
    source_played_ms BIGINT NOT NULL,
    source_last_played_at TIMESTAMPTZ,
    source_imported_at TIMESTAMPTZ NOT NULL,
    target_before_play_count BIGINT,
    target_before_played_ms BIGINT,
    target_before_last_played_at TIMESTAMPTZ,
    moved BOOLEAN NOT NULL,
    CONSTRAINT track_merge_history_summary_primary_key PRIMARY KEY (
        merge_id, account_id, source_namespace, source_instance
    ),
    CONSTRAINT track_merge_history_summary_counts_nonnegative CHECK (
        source_play_count >= 0 AND source_played_ms >= 0
        AND (target_before_play_count IS NULL OR target_before_play_count >= 0)
        AND (target_before_played_ms IS NULL OR target_before_played_ms >= 0)
    )
);

-- An active source editorial lock is dropped only when the survivor already has
-- an active lock for the same field. The survivor's lock wins (stable target
-- precedence); the source row is retained here for exact reversal.
CREATE TABLE track_merge_dropped_field_lock (
    merge_id BIGINT NOT NULL REFERENCES track_merge (id),
    field TEXT NOT NULL,
    locked_value TEXT NOT NULL,
    actor TEXT NOT NULL,
    reason TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    CONSTRAINT track_merge_dropped_field_lock_primary_key PRIMARY KEY (merge_id, field)
);

CREATE TABLE track_merge_dropped_asset_lock (
    merge_id BIGINT PRIMARY KEY REFERENCES track_merge (id),
    actor TEXT NOT NULL,
    reason TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL
);
