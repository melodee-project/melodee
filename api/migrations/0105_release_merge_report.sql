-- ADR-0086: saved report for one standalone administrative Release merge.
--
-- The source Release is deleted in the merge transaction, so this table keeps a
-- bounded snapshot of its identity, its Track memberships and the aggregate
-- decisions. The target keeps a nullable reference for navigation only; the
-- report remains readable if the target is later deleted.

CREATE TABLE release_merge (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    source_public_id UUID NOT NULL,
    source_title TEXT NOT NULL,
    source_main_artist_public_id UUID NOT NULL,
    target_release_id BIGINT REFERENCES release (id) ON DELETE SET NULL,
    target_public_id UUID NOT NULL,
    target_title TEXT NOT NULL,
    actor TEXT NOT NULL,
    reason TEXT NOT NULL,
    counts JSONB NOT NULL,
    source_tracks JSONB NOT NULL,
    merged_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT release_merge_public_id_unique UNIQUE (public_id),
    CONSTRAINT release_merge_source_title_length CHECK (char_length(btrim(source_title)) BETWEEN 1 AND 1000),
    CONSTRAINT release_merge_target_title_length CHECK (char_length(btrim(target_title)) BETWEEN 1 AND 1000),
    CONSTRAINT release_merge_actor_length CHECK (char_length(btrim(actor)) BETWEEN 1 AND 200),
    CONSTRAINT release_merge_reason_length CHECK (char_length(btrim(reason)) BETWEEN 1 AND 500),
    CONSTRAINT release_merge_counts_object CHECK (jsonb_typeof(counts) = 'object'),
    CONSTRAINT release_merge_tracks_array CHECK (jsonb_typeof(source_tracks) = 'array'),
    CONSTRAINT release_merge_counts_bounded CHECK (octet_length(counts::text) <= 65536),
    CONSTRAINT release_merge_tracks_bounded CHECK (octet_length(source_tracks::text) <= 4194304)
);

CREATE INDEX release_merge_merged_idx ON release_merge (merged_at DESC, id DESC);
CREATE INDEX release_merge_target_idx ON release_merge (target_release_id, merged_at DESC);

COMMENT ON TABLE release_merge IS
    'ADR-0086 one-way Release merge report; source identity and Track membership snapshots survive deletion.';
