-- S2-05/S2-03 — Artwork selection and precomputed delivery variants.
--
-- The authoritative image and every derivative are files in the storage boundary;
-- rows hold metadata, digests, dimensions and volume-relative paths only.

CREATE TABLE artwork (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    owner_kind TEXT NOT NULL,
    owner_public_id UUID NOT NULL,
    revision INTEGER NOT NULL,
    source_kind TEXT NOT NULL,
    content_digest TEXT NOT NULL,
    width INTEGER NOT NULL,
    height INTEGER NOT NULL,
    media_type TEXT NOT NULL,
    storage_volume_id BIGINT NOT NULL REFERENCES storage_volume (id),
    relative_path TEXT NOT NULL,
    byte_size BIGINT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    retired_at TIMESTAMPTZ,
    CONSTRAINT artwork_public_id_unique UNIQUE (public_id),
    CONSTRAINT artwork_owner_kind_known CHECK (
        owner_kind IN ('artist', 'release', 'track')
    ),
    CONSTRAINT artwork_source_kind_known CHECK (source_kind IN ('upload', 'provider')),
    CONSTRAINT artwork_revision_positive CHECK (revision >= 1),
    CONSTRAINT artwork_dimensions_positive CHECK (width > 0 AND height > 0),
    CONSTRAINT artwork_digest_shape CHECK (content_digest ~ '^[0-9a-f]{64}$'),
    CONSTRAINT artwork_byte_size_nonnegative CHECK (byte_size >= 0),
    CONSTRAINT artwork_owner_revision_unique UNIQUE (owner_kind, owner_public_id, revision)
);

CREATE UNIQUE INDEX artwork_current_owner_idx ON artwork (owner_kind, owner_public_id)
    WHERE retired_at IS NULL;

CREATE TABLE artwork_variant (
    artwork_id BIGINT NOT NULL REFERENCES artwork (id),
    recipe TEXT NOT NULL,
    width INTEGER NOT NULL,
    height INTEGER NOT NULL,
    format TEXT NOT NULL,
    content_digest TEXT NOT NULL,
    storage_volume_id BIGINT NOT NULL REFERENCES storage_volume (id),
    relative_path TEXT NOT NULL,
    byte_size BIGINT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT artwork_variant_primary_key PRIMARY KEY (artwork_id, recipe, width),
    CONSTRAINT artwork_variant_dimensions_positive CHECK (width > 0 AND height > 0),
    CONSTRAINT artwork_variant_digest_shape CHECK (content_digest ~ '^[0-9a-f]{64}$'),
    CONSTRAINT artwork_variant_byte_size_nonnegative CHECK (byte_size >= 0),
    CONSTRAINT artwork_variant_format_known CHECK (format IN ('jpeg'))
);
