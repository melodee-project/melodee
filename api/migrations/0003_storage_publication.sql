-- S0-05 — Storage volumes, asset locations and pins.
--
-- Encodes the storage boundary:
--   * a volume is one physical location in the single Catalog, with a verified
--     identity marker, an explicit status and an owner epoch used for fencing;
--   * an asset location is text: a deterministic relative path on one volume, a
--     state machine (staged -> published -> verified, or failed) and a generation;
--   * the same asset may have one location per generation on a volume, and the
--     same relative path cannot be claimed twice on one volume;
--   * a pin is a reason + owner row, so reclamation can consult it. Playback pins
--     are rows too, not in-memory state.
--
-- No binary column: paths, statuses and counters only. Object bytes live on the
-- volume and are never persisted here (D15/STO-01).
--
-- Deferred: cross-volume moves and mount-loss state transitions (S2-02), plus any
-- volume-level capability/priority policy.

CREATE TABLE storage_volume (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    mount_path TEXT NOT NULL,
    identity_marker TEXT NOT NULL DEFAULT '.melodee-volume',
    filesystem_device TEXT,
    status TEXT NOT NULL DEFAULT 'active',
    owner_epoch BIGINT NOT NULL DEFAULT 1,
    last_seen_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT storage_volume_public_id_unique UNIQUE (public_id),
    CONSTRAINT storage_volume_mount_unique UNIQUE (mount_path),
    CONSTRAINT storage_volume_name_length CHECK (char_length(btrim(name)) BETWEEN 1 AND 200),
    CONSTRAINT storage_volume_kind_known CHECK (kind IN ('local', 'nas', 'nfs', 'other')),
    CONSTRAINT storage_volume_mount_absolute CHECK (mount_path LIKE '/%'),
    CONSTRAINT storage_volume_marker_length CHECK (
        char_length(btrim(identity_marker)) BETWEEN 1 AND 200
    ),
    CONSTRAINT storage_volume_status_known CHECK (status IN ('active', 'locked', 'missing')),
    CONSTRAINT storage_volume_owner_epoch_positive CHECK (owner_epoch > 0)
);

CREATE TABLE asset_location (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    asset_id BIGINT NOT NULL REFERENCES media_asset (id),
    volume_id BIGINT NOT NULL REFERENCES storage_volume (id),
    relative_path TEXT NOT NULL,
    byte_size BIGINT NOT NULL,
    state TEXT NOT NULL,
    generation INTEGER NOT NULL,
    owner_epoch BIGINT NOT NULL,
    published_at TIMESTAMPTZ,
    verified_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT asset_location_state_known CHECK (
        state IN ('staged', 'published', 'verified', 'failed')
    ),
    CONSTRAINT asset_location_path_relative CHECK (
        relative_path LIKE 'objects/%' AND relative_path NOT LIKE '%..%'
    ),
    CONSTRAINT asset_location_path_length CHECK (char_length(relative_path) BETWEEN 1 AND 1024),
    CONSTRAINT asset_location_byte_size_positive CHECK (byte_size > 0),
    CONSTRAINT asset_location_generation_positive CHECK (generation > 0),
    CONSTRAINT asset_location_owner_epoch_positive CHECK (owner_epoch > 0),
    CONSTRAINT asset_location_verified_needs_timestamp CHECK (
        state <> 'verified' OR verified_at IS NOT NULL
    ),
    -- One generation of an asset has one location; a new generation is required
    -- before a different path may be recorded.
    CONSTRAINT asset_location_generation_unique UNIQUE (asset_id, generation),
    -- One volume path holds at most one object reference.
    CONSTRAINT asset_location_path_unique UNIQUE (volume_id, relative_path)
);

CREATE INDEX asset_location_asset_idx ON asset_location (asset_id);
CREATE INDEX asset_location_volume_idx ON asset_location (volume_id, state);

CREATE TABLE asset_pin (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    asset_id BIGINT NOT NULL REFERENCES media_asset (id),
    reason TEXT NOT NULL,
    owner TEXT NOT NULL,
    expires_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT asset_pin_reason_known CHECK (
        reason IN ('preferred', 'membership', 'playback', 'review', 'sole_copy', 'import')
    ),
    CONSTRAINT asset_pin_owner_length CHECK (char_length(btrim(owner)) BETWEEN 1 AND 200),
    CONSTRAINT asset_pin_unique UNIQUE (asset_id, reason, owner)
);

CREATE INDEX asset_pin_asset_idx ON asset_pin (asset_id);
