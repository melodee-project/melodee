-- GAP-FAV-001 — Artist and Release listener state.
--
-- Favorite and rating are independent, account-scoped facts on canonical
-- Artist/Release identity, matching the existing Track facts. A rating does not
-- imply a favorite, and neither is derived from the other. Dislikes remain
-- Track-only. Deleting an account or a retired entity is handled by the catalog
-- lifecycle; these tables intentionally do not cascade from `account` so an
-- accidental account-row deletion cannot silently erase listener state.

CREATE TABLE artist_favorite (
    account_id BIGINT NOT NULL REFERENCES account (id),
    artist_id BIGINT NOT NULL REFERENCES artist (id),
    favorited_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    source TEXT NOT NULL DEFAULT 'native',
    PRIMARY KEY (account_id, artist_id),
    CONSTRAINT artist_favorite_source_length CHECK (
        char_length(btrim(source)) BETWEEN 1 AND 100
    )
);

CREATE INDEX artist_favorite_artist_idx ON artist_favorite (artist_id);
CREATE INDEX artist_favorite_account_idx ON artist_favorite (account_id, favorited_at);

CREATE TABLE artist_rating (
    account_id BIGINT NOT NULL REFERENCES account (id),
    artist_id BIGINT NOT NULL REFERENCES artist (id),
    rating SMALLINT NOT NULL,
    rated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    source TEXT NOT NULL DEFAULT 'native',
    PRIMARY KEY (account_id, artist_id),
    CONSTRAINT artist_rating_range CHECK (rating BETWEEN 1 AND 5),
    CONSTRAINT artist_rating_source_length CHECK (
        char_length(btrim(source)) BETWEEN 1 AND 100
    )
);

CREATE INDEX artist_rating_artist_idx ON artist_rating (artist_id);
CREATE INDEX artist_rating_account_rating_idx ON artist_rating (account_id, rating);

CREATE TABLE release_favorite (
    account_id BIGINT NOT NULL REFERENCES account (id),
    release_id BIGINT NOT NULL REFERENCES release (id),
    favorited_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    source TEXT NOT NULL DEFAULT 'native',
    PRIMARY KEY (account_id, release_id),
    CONSTRAINT release_favorite_source_length CHECK (
        char_length(btrim(source)) BETWEEN 1 AND 100
    )
);

CREATE INDEX release_favorite_release_idx ON release_favorite (release_id);
CREATE INDEX release_favorite_account_idx ON release_favorite (account_id, favorited_at);

CREATE TABLE release_rating (
    account_id BIGINT NOT NULL REFERENCES account (id),
    release_id BIGINT NOT NULL REFERENCES release (id),
    rating SMALLINT NOT NULL,
    rated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    source TEXT NOT NULL DEFAULT 'native',
    PRIMARY KEY (account_id, release_id),
    CONSTRAINT release_rating_range CHECK (rating BETWEEN 1 AND 5),
    CONSTRAINT release_rating_source_length CHECK (
        char_length(btrim(source)) BETWEEN 1 AND 100
    )
);

CREATE INDEX release_rating_release_idx ON release_rating (release_id);
CREATE INDEX release_rating_account_rating_idx ON release_rating (account_id, rating);
