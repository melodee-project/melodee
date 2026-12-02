-- S0-02 — Canonical Catalog identity, credits, membership and asset references.
--
-- Forward-only migration. Every constraint below encodes an accepted decision:
--
--   * Artist/Track/Release are canonical identities with compact integer primary
--     keys plus opaque UUID public identifiers (see design/evidence/implementation/s0-02.md).
--   * Normalized names are candidate keys, never unique identities. There is no
--     global unique constraint on artist.name_key, artist_alias.name_key,
--     track.title_key or release.title_key.
--   * A Release has exactly one main Artist: a required foreign key column, not a
--     list. Various Artists is a seeded system Artist, not a nullable escape.
--   * A Track is independent of Release membership: membership rows reference a
--     Track, and the same Track may appear at different positions or on different
--     Releases without another Track or asset.
--   * Media assets are referenced by scalar identity (digest algorithm + hex
--     digest) and never stored here (D15/STO-01). No BYTEA, BLOB, OID or large
--     object column exists anywhere in this schema.
--
-- Deferred on purpose, so this migration does not pre-commit another domain:
--   * Storage volume/location publication state — S0-05 (03-storage-and-media).
--   * MQS evidence/assessment tables — S0-03 (09-mqs).
--   * Reporting capture tables — S0-04 (10-statistics-and-reporting).
--   * Auth/session files and tokens — S0-06 (06-auth-and-security).
--   * Job/attempt/resource tables — S0-07 (05-jobs-and-operations).

CREATE TABLE artist (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    kind TEXT NOT NULL,
    display_name TEXT NOT NULL,
    name_key TEXT NOT NULL,
    sort_name TEXT,
    system_key TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    retired_at TIMESTAMPTZ,
    CONSTRAINT artist_public_id_unique UNIQUE (public_id),
    CONSTRAINT artist_kind_known CHECK (
        kind IN ('person', 'group', 'ensemble', 'orchestra', 'choir', 'organization', 'system')
    ),
    CONSTRAINT artist_display_name_length CHECK (char_length(display_name) BETWEEN 1 AND 1000),
    CONSTRAINT artist_name_key_length CHECK (char_length(name_key) BETWEEN 1 AND 4000),
    CONSTRAINT artist_system_key_normalized CHECK (
        system_key IS NULL OR system_key = lower(btrim(system_key))
    ),
    CONSTRAINT artist_system_kind_consistency CHECK (system_key IS NULL OR kind = 'system')
);

-- A system identity key exists at most once, and only on a system Artist.
CREATE UNIQUE INDEX artist_system_key_unique ON artist (system_key)
    WHERE system_key IS NOT NULL;

-- Candidate lookup only. Deliberately non-unique: two evidenced same-name
-- Artists legitimately share a key.
CREATE INDEX artist_name_key_lookup ON artist (name_key)
    WHERE retired_at IS NULL;

CREATE TABLE artist_alias (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    artist_id BIGINT NOT NULL REFERENCES artist (id),
    name TEXT NOT NULL,
    name_key TEXT NOT NULL,
    scope TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT artist_alias_name_length CHECK (char_length(name) BETWEEN 1 AND 1000),
    CONSTRAINT artist_alias_name_key_length CHECK (char_length(name_key) BETWEEN 1 AND 4000),
    CONSTRAINT artist_alias_scope_length CHECK (char_length(btrim(scope)) BETWEEN 1 AND 200),
    CONSTRAINT artist_alias_scoped_unique UNIQUE (artist_id, name_key, scope)
);

CREATE INDEX artist_alias_lookup ON artist_alias (name_key, scope);

-- Typed, namespaced external identity mappings. One accepted mapping per
-- (namespace, value) is enforced; conflicts are retained with their own status
-- instead of overwriting the accepted row.
CREATE TABLE artist_external_identifier (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    artist_id BIGINT NOT NULL REFERENCES artist (id),
    namespace TEXT NOT NULL,
    value TEXT NOT NULL,
    status TEXT NOT NULL,
    evidence_ref TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT artist_external_namespace_length CHECK (char_length(btrim(namespace)) BETWEEN 1 AND 100),
    CONSTRAINT artist_external_value_length CHECK (char_length(value) BETWEEN 1 AND 500),
    CONSTRAINT artist_external_status_known CHECK (status IN ('accepted', 'conflict', 'rejected')),
    CONSTRAINT artist_external_accepted_needs_evidence CHECK (
        status <> 'accepted' OR char_length(btrim(coalesce(evidence_ref, ''))) > 0
    )
);

CREATE UNIQUE INDEX artist_external_accepted_unique
    ON artist_external_identifier (namespace, value)
    WHERE status = 'accepted';

CREATE TABLE track (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    title TEXT NOT NULL,
    title_key TEXT NOT NULL,
    preferred_asset_id BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    retired_at TIMESTAMPTZ,
    CONSTRAINT track_public_id_unique UNIQUE (public_id),
    CONSTRAINT track_title_length CHECK (char_length(title) BETWEEN 1 AND 1000),
    CONSTRAINT track_title_key_length CHECK (char_length(title_key) BETWEEN 1 AND 4000)
);

CREATE INDEX track_title_key_lookup ON track (title_key)
    WHERE retired_at IS NULL;

CREATE TABLE release (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    title TEXT NOT NULL,
    title_key TEXT NOT NULL,
    release_kind TEXT NOT NULL,
    classification TEXT NOT NULL,
    main_artist_id BIGINT NOT NULL REFERENCES artist (id),
    original_year SMALLINT NOT NULL,
    year_precision TEXT NOT NULL DEFAULT 'year',
    original_month SMALLINT,
    original_day SMALLINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    retired_at TIMESTAMPTZ,
    CONSTRAINT release_public_id_unique UNIQUE (public_id),
    CONSTRAINT release_title_length CHECK (char_length(title) BETWEEN 1 AND 1000),
    CONSTRAINT release_title_key_length CHECK (char_length(title_key) BETWEEN 1 AND 4000),
    CONSTRAINT release_kind_known CHECK (release_kind IN ('real', 'virtual')),
    CONSTRAINT release_classification_known CHECK (
        classification IN (
            'studio', 'live', 'compilation', 'soundtrack',
            'original_cast', 'classical', 'spoken_word', 'other'
        )
    ),
    CONSTRAINT release_year_schema_window CHECK (original_year BETWEEN 1877 AND 2200),
    CONSTRAINT release_year_precision_known CHECK (year_precision IN ('year', 'month', 'day')),
    CONSTRAINT release_month_range CHECK (original_month IS NULL OR original_month BETWEEN 1 AND 12),
    CONSTRAINT release_day_range CHECK (original_day IS NULL OR original_day BETWEEN 1 AND 31),
    -- Date parts must match the declared precision, so a year-only release cannot
    -- carry a fabricated January 1 and a precise release cannot lose its parts.
    CONSTRAINT release_date_parts_match_precision CHECK (
        (year_precision = 'year' AND original_month IS NULL AND original_day IS NULL)
        OR (year_precision = 'month' AND original_month IS NOT NULL AND original_day IS NULL)
        OR (year_precision = 'day' AND original_month IS NOT NULL AND original_day IS NOT NULL)
    )
);

CREATE INDEX release_title_key_lookup ON release (title_key)
    WHERE retired_at IS NULL;
CREATE INDEX release_main_artist_lookup ON release (main_artist_id);

-- Additional contextual participation. There is no 'main_artist' role here: the
-- Release's single main Artist is release.main_artist_id.
CREATE TABLE release_credit (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    release_id BIGINT NOT NULL REFERENCES release (id),
    artist_id BIGINT NOT NULL REFERENCES artist (id),
    role TEXT NOT NULL,
    position SMALLINT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT release_credit_role_known CHECK (
        role IN (
            'composer', 'lyricist', 'arranger', 'conductor', 'orchestra',
            'ensemble', 'soloist', 'narrator', 'producer', 'remixer', 'other'
        )
    ),
    CONSTRAINT release_credit_position_range CHECK (position BETWEEN 1 AND 1000),
    CONSTRAINT release_credit_slot_unique UNIQUE (release_id, role, position),
    CONSTRAINT release_credit_artist_role_unique UNIQUE (release_id, artist_id, role)
);

CREATE TABLE release_membership (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    release_id BIGINT NOT NULL REFERENCES release (id),
    track_id BIGINT NOT NULL REFERENCES track (id),
    disc_number SMALLINT NOT NULL DEFAULT 1,
    position SMALLINT NOT NULL,
    is_addition BOOLEAN NOT NULL DEFAULT FALSE,
    display_title TEXT,
    source_edition TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT release_membership_public_id_unique UNIQUE (public_id),
    CONSTRAINT release_membership_disc_range CHECK (disc_number BETWEEN 1 AND 1000),
    CONSTRAINT release_membership_position_range CHECK (position BETWEEN 1 AND 5000),
    CONSTRAINT release_membership_display_title_length CHECK (
        display_title IS NULL OR char_length(display_title) BETWEEN 1 AND 1000
    ),
    -- One position holds at most one membership. A Track may still appear twice
    -- at two different positions; that is intentional repetition, not a duplicate.
    CONSTRAINT release_membership_position_unique UNIQUE (release_id, disc_number, position)
);

CREATE INDEX release_membership_track_lookup ON release_membership (track_id);

-- Track Artist credits. A source billing string is retained on the relationship
-- and never becomes an Artist.
CREATE TABLE track_artist_credit (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    track_id BIGINT NOT NULL REFERENCES track (id),
    artist_id BIGINT NOT NULL REFERENCES artist (id),
    role TEXT NOT NULL,
    position SMALLINT NOT NULL,
    billing_text TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT track_credit_role_known CHECK (
        role IN (
            'primary_artist', 'featured_artist', 'composer', 'lyricist', 'arranger',
            'conductor', 'orchestra', 'ensemble', 'soloist', 'narrator',
            'producer', 'remixer', 'other'
        )
    ),
    CONSTRAINT track_credit_position_range CHECK (position BETWEEN 1 AND 1000),
    CONSTRAINT track_credit_billing_length CHECK (
        billing_text IS NULL OR char_length(billing_text) BETWEEN 1 AND 1000
    ),
    CONSTRAINT track_credit_slot_unique UNIQUE (track_id, role, position),
    CONSTRAINT track_credit_artist_role_unique UNIQUE (track_id, artist_id, role)
);

-- Immutable media asset identity. Content bytes live on a Storage Volume; this
-- row is scalar metadata plus the digest that identifies the content. Physical
-- location/publication state belongs to S0-05 and is intentionally absent.
CREATE TABLE media_asset (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    track_id BIGINT NOT NULL REFERENCES track (id),
    digest_algorithm TEXT NOT NULL,
    content_digest TEXT NOT NULL,
    byte_size BIGINT NOT NULL,
    media_format TEXT NOT NULL,
    sample_rate_hz INTEGER,
    channel_count SMALLINT,
    duration_ms BIGINT,
    published_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT media_asset_public_id_unique UNIQUE (public_id),
    CONSTRAINT media_asset_digest_algorithm_known CHECK (digest_algorithm IN ('sha256')),
    CONSTRAINT media_asset_digest_shape CHECK (content_digest ~ '^[0-9a-f]{64}$'),
    CONSTRAINT media_asset_byte_size_positive CHECK (byte_size > 0),
    CONSTRAINT media_asset_format_known CHECK (
        media_format IN ('mp3', 'flac', 'm4a', 'ogg', 'opus', 'wav')
    ),
    CONSTRAINT media_asset_sample_rate_positive CHECK (
        sample_rate_hz IS NULL OR sample_rate_hz > 0
    ),
    CONSTRAINT media_asset_channel_count_positive CHECK (
        channel_count IS NULL OR channel_count > 0
    ),
    CONSTRAINT media_asset_duration_positive CHECK (duration_ms IS NULL OR duration_ms > 0),
    -- Identical bytes are one asset identity within one digest algorithm.
    CONSTRAINT media_asset_digest_unique UNIQUE (digest_algorithm, content_digest),
    -- Supports the composite foreign key below.
    CONSTRAINT media_asset_id_track_unique UNIQUE (id, track_id)
);

-- A Track's preferred asset must be an asset of that same Track. The composite
-- foreign key makes a cross-Track preferred reference unrepresentable.
ALTER TABLE track
    ADD CONSTRAINT track_preferred_asset_same_track
    FOREIGN KEY (preferred_asset_id, id) REFERENCES media_asset (id, track_id)
    DEFERRABLE INITIALLY DEFERRED;

-- Durable merge redirects, one table per entity type so a redirect can never
-- change entity kind. Acyclicity is enforced by the resolver and by the merge
-- workflow that ships in S2-01; a self-edge is rejected here.
CREATE TABLE artist_redirect (
    from_artist_id BIGINT PRIMARY KEY REFERENCES artist (id),
    to_artist_id BIGINT NOT NULL REFERENCES artist (id),
    reason TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT artist_redirect_not_self CHECK (from_artist_id <> to_artist_id),
    CONSTRAINT artist_redirect_reason_length CHECK (char_length(btrim(reason)) BETWEEN 1 AND 500)
);

CREATE TABLE release_redirect (
    from_release_id BIGINT PRIMARY KEY REFERENCES release (id),
    to_release_id BIGINT NOT NULL REFERENCES release (id),
    reason TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT release_redirect_not_self CHECK (from_release_id <> to_release_id),
    CONSTRAINT release_redirect_reason_length CHECK (char_length(btrim(reason)) BETWEEN 1 AND 500)
);

CREATE TABLE track_redirect (
    from_track_id BIGINT PRIMARY KEY REFERENCES track (id),
    to_track_id BIGINT NOT NULL REFERENCES track (id),
    reason TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT track_redirect_not_self CHECK (from_track_id <> to_track_id),
    CONSTRAINT track_redirect_reason_length CHECK (char_length(btrim(reason)) BETWEEN 1 AND 500)
);

-- Reserved system identity. The public identifier is a fixed constant shared with
-- melodee-domain (`VARIOUS_ARTISTS_PUBLIC_ID`); a database test asserts parity so
-- the two definitions cannot drift. This row is never created by resolution.
INSERT INTO artist (public_id, kind, display_name, name_key, system_key)
VALUES (
    '01930000-0000-7000-8000-000000000001',
    'system',
    'Various Artists',
    'various artists',
    'various_artists'
);
