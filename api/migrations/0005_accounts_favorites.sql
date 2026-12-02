-- S1-01 — Accounts and canonical Track favorites.
--
-- A favorite is attached to the canonical Track, never to an asset, membership or
-- source occurrence. Replacing preferred audio, adding a Release membership,
-- merging a metadata field or a future redirect therefore cannot move or lose the
-- favorite. One account has at most one state row per Track.
--
-- `account` is the Melodee account identity; login methods (S3) attach to it and
-- never define it. No email address, credential or token is stored here.
--
-- No binary columns.

CREATE TABLE account (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    display_name TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'active',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT account_public_id_unique UNIQUE (public_id),
    CONSTRAINT account_display_name_length CHECK (char_length(btrim(display_name)) BETWEEN 1 AND 200),
    CONSTRAINT account_status_known CHECK (status IN ('active', 'disabled'))
);

CREATE TABLE track_favorite (
    account_id BIGINT NOT NULL REFERENCES account (id),
    track_id BIGINT NOT NULL REFERENCES track (id),
    favorited_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    source TEXT NOT NULL DEFAULT 'native',
    PRIMARY KEY (account_id, track_id),
    CONSTRAINT track_favorite_source_length CHECK (char_length(btrim(source)) BETWEEN 1 AND 100)
);

CREATE INDEX track_favorite_track_idx ON track_favorite (track_id);
CREATE INDEX track_favorite_account_idx ON track_favorite (account_id, favorited_at);
