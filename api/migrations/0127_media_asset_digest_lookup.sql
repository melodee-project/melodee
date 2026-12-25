-- Restore a non-unique B-tree lookup index on (digest_algorithm, content_digest)
-- after migration 0075 replaced UNIQUE (digest_algorithm, content_digest) with
-- UNIQUE (track_id, digest_algorithm, content_digest). Combined with the UNION
-- lookup queries in catalog::digest_owners and catalog::asset_facts_by_digest,
-- both published and source digest lookups avoid full media_asset scans.
CREATE INDEX IF NOT EXISTS media_asset_digest_lookup_idx
    ON media_asset (digest_algorithm, content_digest);
