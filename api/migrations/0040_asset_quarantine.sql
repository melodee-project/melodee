-- S2-02 — Administrative quarantine for a media asset.
--
-- Quarantined assets retain their bytes/locations but are excluded from playback
-- and new preferred selection until explicitly released.

ALTER TABLE media_asset
    DROP CONSTRAINT media_asset_lifecycle_known,
    ADD COLUMN quarantined_at TIMESTAMPTZ,
    ADD CONSTRAINT media_asset_lifecycle_known CHECK (
        lifecycle_state IN ('available', 'reclaiming', 'reclaimed', 'quarantined')
    ),
    ADD CONSTRAINT media_asset_quarantined_has_time CHECK (
        lifecycle_state <> 'quarantined' OR quarantined_at IS NOT NULL
    );
