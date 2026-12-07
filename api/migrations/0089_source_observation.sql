-- ADR-0053: persisted observed track count per ingestion source, linked to
-- the resolved release. Additive: counts, paths and identifiers only.
CREATE TABLE source_observation (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    source_path TEXT NOT NULL,
    release_id BIGINT REFERENCES release (id) ON DELETE CASCADE,
    observed_track_count INTEGER NOT NULL,
    observed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT source_observation_public_unique UNIQUE (public_id),
    CONSTRAINT source_observation_path_unique UNIQUE (source_path),
    CONSTRAINT source_observation_count_nonnegative CHECK (observed_track_count >= 0)
);

CREATE INDEX source_observation_release_idx ON source_observation (release_id);