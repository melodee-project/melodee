CREATE INDEX media_asset_inventory_idx ON media_asset (id DESC);
CREATE INDEX media_asset_lifecycle_inventory_idx ON media_asset (lifecycle_state, id DESC);
CREATE INDEX media_asset_format_inventory_idx ON media_asset (media_format, id DESC);
CREATE INDEX media_asset_track_inventory_idx ON media_asset (track_id);
CREATE INDEX asset_location_current_idx ON asset_location (asset_id, generation DESC);
