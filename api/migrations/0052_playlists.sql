-- S4-02/C2 — Playlists with stable ordered entry identity.
--
-- A playlist entry is an occurrence: the same canonical Track may appear at
-- several positions intentionally (encore, reprise, multiple performers). Entry
-- identity is therefore its own public id, never the Track id.
--
-- Playlist revisions provide optimistic concurrency for metadata, entries and
-- imports. Dynamic playlists persist validated MQL; they hold no entries and are
-- evaluated at read time. Concert playlists add optional concert metadata and
-- per-entry section/note labels (opening act, encore, guest).
--
-- Import receipts are bounded metadata (digest + applied revision), never the
-- imported document or binary data.

CREATE TABLE playlist (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    account_id BIGINT NOT NULL REFERENCES account (id),
    title TEXT NOT NULL,
    title_key TEXT NOT NULL,
    description TEXT,
    kind TEXT NOT NULL,
    visibility TEXT NOT NULL DEFAULT 'private',
    mql_query TEXT,
    mql_version TEXT,
    concert_artist_id BIGINT REFERENCES artist (id),
    concert_date DATE,
    concert_venue TEXT,
    concert_city TEXT,
    revision BIGINT NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    retired_at TIMESTAMPTZ,
    CONSTRAINT playlist_public_id_unique UNIQUE (public_id),
    CONSTRAINT playlist_kind_known CHECK (kind IN ('static', 'dynamic', 'concert')),
    CONSTRAINT playlist_visibility_known CHECK (visibility IN ('private', 'public')),
    CONSTRAINT playlist_title_length CHECK (char_length(btrim(title)) BETWEEN 1 AND 200),
    CONSTRAINT playlist_title_key_length CHECK (char_length(title_key) BETWEEN 1 AND 2000),
    CONSTRAINT playlist_description_length CHECK (
        description IS NULL OR char_length(description) <= 2000
    ),
    CONSTRAINT playlist_revision_positive CHECK (revision >= 1),
    CONSTRAINT playlist_dynamic_has_mql CHECK (
        (kind = 'dynamic' AND mql_query IS NOT NULL AND mql_version = 'mql/1')
        OR (kind <> 'dynamic' AND mql_query IS NULL AND mql_version IS NULL)
    ),
    CONSTRAINT playlist_mql_length CHECK (
        mql_query IS NULL OR octet_length(mql_query) <= 2000
    ),
    CONSTRAINT playlist_concert_metadata CHECK (
        kind = 'concert'
        OR (concert_artist_id IS NULL AND concert_date IS NULL
            AND concert_venue IS NULL AND concert_city IS NULL)
    ),
    CONSTRAINT playlist_venue_length CHECK (
        concert_venue IS NULL OR char_length(concert_venue) BETWEEN 1 AND 300
    ),
    CONSTRAINT playlist_city_length CHECK (
        concert_city IS NULL OR char_length(concert_city) BETWEEN 1 AND 200
    )
);

CREATE INDEX playlist_account_idx ON playlist (account_id, id);
CREATE INDEX playlist_public_idx ON playlist (visibility, id) WHERE retired_at IS NULL;

CREATE TABLE playlist_entry (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    playlist_id BIGINT NOT NULL REFERENCES playlist (id),
    track_id BIGINT NOT NULL REFERENCES track (id),
    position INTEGER NOT NULL,
    section TEXT,
    note TEXT,
    added_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT playlist_entry_public_id_unique UNIQUE (public_id),
    CONSTRAINT playlist_entry_position_range CHECK (position BETWEEN 1 AND 10000),
    CONSTRAINT playlist_entry_section_length CHECK (
        section IS NULL OR char_length(section) BETWEEN 1 AND 100
    ),
    CONSTRAINT playlist_entry_note_length CHECK (
        note IS NULL OR char_length(note) BETWEEN 1 AND 200
    ),
    -- Deferred so a reorder can rewrite every position inside one transaction.
    CONSTRAINT playlist_entry_position_unique UNIQUE (playlist_id, position)
        DEFERRABLE INITIALLY DEFERRED
);

CREATE INDEX playlist_entry_playlist_idx ON playlist_entry (playlist_id, position);
CREATE INDEX playlist_entry_track_idx ON playlist_entry (track_id);

CREATE TABLE playlist_import (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    account_id BIGINT NOT NULL REFERENCES account (id),
    idempotency_key TEXT NOT NULL,
    request_digest TEXT NOT NULL,
    playlist_public_id UUID NOT NULL,
    mode TEXT NOT NULL,
    applied_revision BIGINT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT playlist_import_public_id_unique UNIQUE (public_id),
    CONSTRAINT playlist_import_key_unique UNIQUE (account_id, idempotency_key),
    CONSTRAINT playlist_import_key_length CHECK (char_length(idempotency_key) BETWEEN 1 AND 200),
    CONSTRAINT playlist_import_digest_shape CHECK (request_digest ~ '^[0-9a-f]{64}$'),
    CONSTRAINT playlist_import_mode_known CHECK (mode IN ('create', 'append', 'replace')),
    CONSTRAINT playlist_import_revision_positive CHECK (applied_revision >= 1)
);

-- Playlists may carry optional artwork through the existing revisioned artwork
-- pipeline; the owner kind must be accepted by the artwork table.
ALTER TABLE artwork DROP CONSTRAINT artwork_owner_kind_known;
ALTER TABLE artwork ADD CONSTRAINT artwork_owner_kind_known
    CHECK (owner_kind IN ('artist', 'release', 'track', 'playlist'));

-- Playlist occurrence identity follows canonical Track identity through merge and
-- split; the merge journal must accept the new reference kind.
ALTER TABLE track_merge_reference DROP CONSTRAINT track_merge_reference_kind_known;
ALTER TABLE track_merge_reference ADD CONSTRAINT track_merge_reference_kind_known
    CHECK (kind IN ('membership', 'asset', 'credit', 'listening_event', 'playlist_entry'));
