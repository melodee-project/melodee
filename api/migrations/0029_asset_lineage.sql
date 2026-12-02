-- S2-04/V23 — Measured source lineage and bitrate facts on the media asset.
--
-- These are observed source facts, not a quality verdict. Unknown remains NULL.

ALTER TABLE media_asset ADD COLUMN bitrate_kbps INTEGER;
ALTER TABLE media_asset ADD COLUMN source_lineage TEXT;
ALTER TABLE media_asset ADD CONSTRAINT media_asset_bitrate_positive CHECK (
    bitrate_kbps IS NULL OR bitrate_kbps > 0
);
ALTER TABLE media_asset ADD CONSTRAINT media_asset_lineage_known CHECK (
    source_lineage IS NULL OR source_lineage IN (
        'verified_lossless', 'verified_encoded', 'known_lossy', 'unknown'
    )
);
