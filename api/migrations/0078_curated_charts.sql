-- 0078: Curated release charts.
--
-- A chart is an ordered editorial collection of Releases (the legacy C#
-- Chart/ChartItem model). Rows may be linked to a canonical Release; an
-- unlinked row still carries the printed artist and album so a chart can be
-- imported before the catalog contains the release. Charts are read-only for
-- listeners and invisible rows are never listed.

CREATE TABLE chart (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    slug TEXT NOT NULL,
    title TEXT NOT NULL,
    source_name TEXT,
    source_url TEXT,
    year SMALLINT,
    description TEXT,
    tags TEXT,
    is_visible BOOLEAN NOT NULL DEFAULT TRUE,
    is_generated_playlist_enabled BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ,
    CONSTRAINT chart_slug_unique UNIQUE (slug),
    CONSTRAINT chart_slug_format CHECK (
        slug ~ '^[a-z0-9]+(-[a-z0-9]+)*$' AND char_length(slug) BETWEEN 1 AND 200
    ),
    CONSTRAINT chart_title_length CHECK (char_length(title) BETWEEN 1 AND 1000),
    CONSTRAINT chart_year_window CHECK (year IS NULL OR year BETWEEN 1877 AND 2200)
);

CREATE INDEX chart_visible_listing ON chart (is_visible, lower(title), slug);

CREATE TABLE chart_item (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    chart_id BIGINT NOT NULL REFERENCES chart (id) ON DELETE CASCADE,
    rank INTEGER NOT NULL,
    artist_name TEXT NOT NULL,
    album_title TEXT NOT NULL,
    release_year SMALLINT,
    linked_release_id BIGINT REFERENCES release (id) ON DELETE SET NULL,
    link_status SMALLINT NOT NULL DEFAULT 0,
    link_confidence NUMERIC(5, 4),
    link_notes TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ,
    CONSTRAINT chart_item_rank_positive CHECK (rank > 0),
    CONSTRAINT chart_item_artist_length CHECK (char_length(artist_name) BETWEEN 1 AND 1000),
    CONSTRAINT chart_item_album_length CHECK (char_length(album_title) BETWEEN 1 AND 1000),
    CONSTRAINT chart_item_rank_unique UNIQUE (chart_id, rank)
);

CREATE INDEX chart_item_chart_rank ON chart_item (chart_id, rank);
CREATE INDEX chart_item_linked_release ON chart_item (linked_release_id)
    WHERE linked_release_id IS NOT NULL;
