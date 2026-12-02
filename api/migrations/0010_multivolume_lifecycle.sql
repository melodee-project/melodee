-- S2-02 — Multi-volume placement and atomic asset lifecycle.
--
-- Volumes gain a placement priority and a free-space reserve. Media assets gain a
-- small lifecycle state that coordinates reclamation with new references and
-- pins. Locations gain `moving`/`retired`/`reclaimed` states and timestamps so a
-- cross-volume copy can switch the reference before the old generation is
-- removed. All columns are scalar metadata.

ALTER TABLE storage_volume
    ADD COLUMN placement_priority INTEGER NOT NULL DEFAULT 100,
    ADD COLUMN min_free_bytes BIGINT NOT NULL DEFAULT 0,
    ADD CONSTRAINT storage_volume_priority_range CHECK (placement_priority BETWEEN 0 AND 10_000),
    ADD CONSTRAINT storage_volume_min_free_nonnegative CHECK (min_free_bytes >= 0);

ALTER TABLE media_asset
    ADD COLUMN lifecycle_state TEXT NOT NULL DEFAULT 'available',
    ADD COLUMN reclaim_owner TEXT,
    ADD COLUMN reclaim_claimed_at TIMESTAMPTZ,
    ADD COLUMN reclaimed_at TIMESTAMPTZ,
    ADD CONSTRAINT media_asset_lifecycle_known CHECK (
        lifecycle_state IN ('available', 'reclaiming', 'reclaimed')
    ),
    ADD CONSTRAINT media_asset_reclaiming_has_claim CHECK (
        lifecycle_state <> 'reclaiming'
        OR (reclaim_owner IS NOT NULL AND reclaim_claimed_at IS NOT NULL)
    ),
    ADD CONSTRAINT media_asset_reclaimed_has_time CHECK (
        lifecycle_state <> 'reclaimed' OR reclaimed_at IS NOT NULL
    );

CREATE INDEX media_asset_lifecycle_idx ON media_asset (lifecycle_state);

ALTER TABLE asset_location
    ADD COLUMN retired_at TIMESTAMPTZ,
    ADD COLUMN reclaimed_at TIMESTAMPTZ;

ALTER TABLE asset_location
    DROP CONSTRAINT asset_location_state_known;

ALTER TABLE asset_location
    ADD CONSTRAINT asset_location_state_known CHECK (
        state IN ('staged', 'published', 'verified', 'failed', 'moving', 'retired', 'reclaimed')
    ),
    ADD CONSTRAINT asset_location_retired_has_time CHECK (
        state <> 'retired' OR retired_at IS NOT NULL
    ),
    ADD CONSTRAINT asset_location_reclaimed_has_time CHECK (
        state <> 'reclaimed' OR reclaimed_at IS NOT NULL
    );

CREATE INDEX asset_location_retired_idx ON asset_location (asset_id, state)
    WHERE state = 'retired';
