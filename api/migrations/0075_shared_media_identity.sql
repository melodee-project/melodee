-- Separate physical byte identity from semantic Track association (DATA-02).
--
-- Previously a content digest could belong to exactly one Track. That made
-- "same bytes, different recording" unrepresentable and forced exact-byte
-- ingestion to either collapse distinct recordings or refuse the second Track.
-- A digest proves physical byte identity; it does not by itself prove that two
-- source observations are the same musical recording.
--
-- The asset row remains the Track-scoped semantic association (title, credits,
-- preferred asset, listener state). Two reviewed distinct Tracks may now each
-- own an asset row with the same digest, and they may share the same published
-- object location. Unreviewed conflicts still go to the ingestion review queue;
-- this migration only removes the representation barrier.
ALTER TABLE media_asset DROP CONSTRAINT IF EXISTS media_asset_digest_unique;
ALTER TABLE media_asset
    ADD CONSTRAINT media_asset_track_digest_unique
    UNIQUE (track_id, digest_algorithm, content_digest);

-- A published object may be referenced by more than one asset row. Reclamation
-- and moves must therefore be reference aware; the check is enforced in the
-- store layer and this index supports it.
ALTER TABLE asset_location DROP CONSTRAINT IF EXISTS asset_location_path_unique;
CREATE INDEX asset_location_shared_path_idx
    ON asset_location (volume_id, relative_path, asset_id);
