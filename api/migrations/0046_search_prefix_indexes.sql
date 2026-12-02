-- Deterministic byte-order prefix range indexes. The default database collation
-- may treat a max-codepoint sentinel as ignorable, so prefix bounds explicitly
-- use the C collation and these expression indexes.
CREATE INDEX artist_name_key_prefix_c ON artist (name_key COLLATE "C")
    WHERE retired_at IS NULL;
CREATE INDEX release_title_key_prefix_c ON release (title_key COLLATE "C")
    WHERE retired_at IS NULL;
CREATE INDEX track_title_key_prefix_c ON track (title_key COLLATE "C")
    WHERE retired_at IS NULL;
