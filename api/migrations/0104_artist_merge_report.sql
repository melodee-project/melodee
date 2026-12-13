-- ADR-0074: saved report for one administrative Artist merge.
--
-- The merge is one-way: the source Artist and absorbed source Releases are
-- hard-deleted, so this table keeps a bounded scalar snapshot of their public
-- identities plus the exact Release mapping and counts. It stores no binary
-- object, credential, contact address or media payload.

CREATE TABLE artist_merge (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    source_public_id UUID NOT NULL,
    source_display_name TEXT NOT NULL,
    target_artist_id BIGINT REFERENCES artist (id) ON DELETE SET NULL,
    target_public_id UUID NOT NULL,
    target_display_name TEXT NOT NULL,
    actor TEXT NOT NULL,
    reason TEXT NOT NULL,
    release_mappings JSONB NOT NULL,
    counts JSONB NOT NULL,
    merged_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT artist_merge_public_id_unique UNIQUE (public_id),
    CONSTRAINT artist_merge_source_name_length CHECK (
        char_length(btrim(source_display_name)) BETWEEN 1 AND 1000
    ),
    CONSTRAINT artist_merge_target_name_length CHECK (
        char_length(btrim(target_display_name)) BETWEEN 1 AND 1000
    ),
    CONSTRAINT artist_merge_actor_length CHECK (char_length(btrim(actor)) BETWEEN 1 AND 200),
    CONSTRAINT artist_merge_reason_length CHECK (char_length(btrim(reason)) BETWEEN 3 AND 500),
    CONSTRAINT artist_merge_mapping_array CHECK (jsonb_typeof(release_mappings) = 'array'),
    CONSTRAINT artist_merge_counts_object CHECK (jsonb_typeof(counts) = 'object'),
    CONSTRAINT artist_merge_mapping_bounded CHECK (
        octet_length(release_mappings::text) <= 2097152
    ),
    CONSTRAINT artist_merge_counts_bounded CHECK (octet_length(counts::text) <= 65536)
);

CREATE INDEX artist_merge_target_idx ON artist_merge (target_artist_id, merged_at DESC);
CREATE INDEX artist_merge_merged_idx ON artist_merge (merged_at DESC, id DESC);

COMMENT ON TABLE artist_merge IS
    'ADR-0074 one-way Artist merge report; source identities are scalar snapshots because the source rows are deleted.';
