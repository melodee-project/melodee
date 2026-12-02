-- Leading `%term%` search needs a trigram index; a B-tree on title_key cannot
-- serve it. These are derived indexes only: authoritative titles/keys remain in
-- their normalized columns.
CREATE EXTENSION IF NOT EXISTS pg_trgm;

CREATE INDEX artist_name_key_trgm ON artist USING gin (name_key gin_trgm_ops)
    WHERE retired_at IS NULL;
CREATE INDEX release_title_key_trgm ON release USING gin (title_key gin_trgm_ops)
    WHERE retired_at IS NULL;
CREATE INDEX track_title_key_trgm ON track USING gin (title_key gin_trgm_ops)
    WHERE retired_at IS NULL;
