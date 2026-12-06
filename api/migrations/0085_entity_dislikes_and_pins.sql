-- Entity dislikes and listener pins (ADR-0042).
--
-- Artist/Release dislikes complete the legacy IsHated facts alongside the
-- existing Track dislike. Pins are a separate listener state: a pinned entity is
-- not a favorite, and the source sort order is preserved.

CREATE TABLE artist_dislike (
    account_id BIGINT NOT NULL REFERENCES account (id),
    artist_id BIGINT NOT NULL REFERENCES artist (id),
    disliked_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    source TEXT NOT NULL DEFAULT 'native',
    PRIMARY KEY (account_id, artist_id),
    CONSTRAINT artist_dislike_source_length CHECK (
        char_length(btrim(source)) BETWEEN 1 AND 100
    )
);

CREATE INDEX artist_dislike_artist_idx ON artist_dislike (artist_id);

CREATE TABLE release_dislike (
    account_id BIGINT NOT NULL REFERENCES account (id),
    release_id BIGINT NOT NULL REFERENCES release (id),
    disliked_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    source TEXT NOT NULL DEFAULT 'native',
    PRIMARY KEY (account_id, release_id),
    CONSTRAINT release_dislike_source_length CHECK (
        char_length(btrim(source)) BETWEEN 1 AND 100
    )
);

CREATE INDEX release_dislike_release_idx ON release_dislike (release_id);

CREATE TABLE track_pin (
    account_id BIGINT NOT NULL REFERENCES account (id),
    track_id BIGINT NOT NULL REFERENCES track (id),
    pinned_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    sort_order INTEGER NOT NULL DEFAULT 0,
    source TEXT NOT NULL DEFAULT 'native',
    PRIMARY KEY (account_id, track_id),
    CONSTRAINT track_pin_sort_order_range CHECK (sort_order BETWEEN -1000000 AND 1000000),
    CONSTRAINT track_pin_source_length CHECK (
        char_length(btrim(source)) BETWEEN 1 AND 100
    )
);

CREATE INDEX track_pin_account_idx ON track_pin (account_id, sort_order, pinned_at);

CREATE TABLE artist_pin (
    account_id BIGINT NOT NULL REFERENCES account (id),
    artist_id BIGINT NOT NULL REFERENCES artist (id),
    pinned_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    sort_order INTEGER NOT NULL DEFAULT 0,
    source TEXT NOT NULL DEFAULT 'native',
    PRIMARY KEY (account_id, artist_id),
    CONSTRAINT artist_pin_sort_order_range CHECK (sort_order BETWEEN -1000000 AND 1000000),
    CONSTRAINT artist_pin_source_length CHECK (
        char_length(btrim(source)) BETWEEN 1 AND 100
    )
);

CREATE INDEX artist_pin_account_idx ON artist_pin (account_id, sort_order, pinned_at);

CREATE TABLE release_pin (
    account_id BIGINT NOT NULL REFERENCES account (id),
    release_id BIGINT NOT NULL REFERENCES release (id),
    pinned_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    sort_order INTEGER NOT NULL DEFAULT 0,
    source TEXT NOT NULL DEFAULT 'native',
    PRIMARY KEY (account_id, release_id),
    CONSTRAINT release_pin_sort_order_range CHECK (sort_order BETWEEN -1000000 AND 1000000),
    CONSTRAINT release_pin_source_length CHECK (
        char_length(btrim(source)) BETWEEN 1 AND 100
    )
);

CREATE INDEX release_pin_account_idx ON release_pin (account_id, sort_order, pinned_at);

ALTER TABLE user_state_import_item
    DROP CONSTRAINT user_state_import_item_kind_known;

ALTER TABLE user_state_import_item
    ADD CONSTRAINT user_state_import_item_kind_known CHECK (
        kind IN ('favorite', 'rating', 'dislike', 'history_event', 'history_summary',
                 'playlist', 'preference', 'artist_favorite', 'artist_rating',
                 'release_favorite', 'release_rating', 'artist_dislike',
                 'release_dislike', 'track_pin', 'artist_pin', 'release_pin')
    );

-- Pins follow canonical Track identity on a merge; the journal preserves the
-- source row and whether it moved or was reconciled against an existing pin.
CREATE TABLE track_merge_pin (
    merge_id BIGINT NOT NULL REFERENCES track_merge (id),
    account_id BIGINT NOT NULL REFERENCES account (id),
    pinned_at TIMESTAMPTZ NOT NULL,
    sort_order INTEGER NOT NULL,
    source TEXT NOT NULL,
    moved BOOLEAN NOT NULL,
    CONSTRAINT track_merge_pin_primary_key PRIMARY KEY (merge_id, account_id)
);

ALTER TABLE track_merge_reference
    DROP CONSTRAINT track_merge_reference_kind_known;

ALTER TABLE track_merge_reference
    ADD CONSTRAINT track_merge_reference_kind_known CHECK (
        kind IN (
            'membership', 'asset', 'credit', 'listening_event', 'playlist_entry',
            'field_lock', 'asset_lock', 'import_item', 'unresolved_reference', 'pin'
        )
    );
