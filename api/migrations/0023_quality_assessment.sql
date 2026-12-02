-- V24/S2-04 — Persisted MQS/AQS assessments.
--
-- One current assessment per Track revision; older rows remain for comparison and
-- are labeled stale by policy revision. Scores are nullable when evidence is
-- insufficient; they are never replaced by zero. Concerns/flags are normalized.

CREATE TABLE quality_assessment (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    track_id BIGINT NOT NULL REFERENCES track (id),
    asset_id BIGINT REFERENCES media_asset (id),
    revision INTEGER NOT NULL,
    policy_revision INTEGER NOT NULL,
    registry_version INTEGER NOT NULL,
    metadata_score INTEGER,
    audio_score INTEGER,
    combined_score INTEGER,
    metadata_status TEXT NOT NULL,
    audio_status TEXT NOT NULL,
    eligible BOOLEAN NOT NULL,
    evidence_mask BIGINT NOT NULL DEFAULT 0,
    assessed_at TIMESTAMPTZ NOT NULL,
    retired_at TIMESTAMPTZ,
    CONSTRAINT quality_assessment_public_id_unique UNIQUE (public_id),
    CONSTRAINT quality_assessment_revision_positive CHECK (revision >= 1),
    CONSTRAINT quality_assessment_policy_positive CHECK (policy_revision >= 1),
    CONSTRAINT quality_assessment_track_revision_unique UNIQUE (track_id, revision),
    CONSTRAINT quality_assessment_scores_range CHECK (
        (metadata_score IS NULL OR metadata_score BETWEEN 0 AND 100)
        AND (audio_score IS NULL OR audio_score BETWEEN 0 AND 100)
        AND (combined_score IS NULL OR combined_score BETWEEN 0 AND 100)
    ),
    CONSTRAINT quality_assessment_mask_nonnegative CHECK (evidence_mask >= 0)
);

CREATE UNIQUE INDEX quality_assessment_current_track
    ON quality_assessment (track_id) WHERE retired_at IS NULL;
CREATE INDEX quality_assessment_asset_idx ON quality_assessment (asset_id);

CREATE TABLE quality_assessment_flag (
    assessment_id BIGINT NOT NULL REFERENCES quality_assessment (id) ON DELETE CASCADE,
    flag TEXT NOT NULL,
    CONSTRAINT quality_assessment_flag_primary_key PRIMARY KEY (assessment_id, flag),
    CONSTRAINT quality_assessment_flag_length CHECK (char_length(flag) BETWEEN 1 AND 100)
);
