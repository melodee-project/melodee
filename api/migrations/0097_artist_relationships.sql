-- ADR-0063: Artist-to-Artist relationships and multi-source evidence provenance.
--
-- Forward-only migration. Preserves strict separation from canonical Artist identity,
-- artist_alias, artist_redirect, release_credit, and track_artist_credit:
--   * Each factual relationship is stored once; symmetric `collaborates_with` edges
--     enforce canonical ordering (`source_artist_id < target_artist_id`).
--   * Full partial-date uniqueness uses PostgreSQL `NULLS NOT DISTINCT` across all
--     supported date components (excluding mutable `ended`), preventing accidental
--     duplicates while allowing multiple distinct periods within a single calendar year.
--   * Calendar-date CHECK constraints enforce valid month/day combinations including
--     leap-year rules whenever complete date components are provided.
--   * Partial covering indexes keep 1-hop verified Artist search expansion fast.

CREATE TABLE artist_relationship (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    source_artist_id BIGINT NOT NULL REFERENCES artist (id),
    target_artist_id BIGINT NOT NULL REFERENCES artist (id),
    relationship_type TEXT NOT NULL,
    start_year SMALLINT,
    start_month SMALLINT,
    start_day SMALLINT,
    end_year SMALLINT,
    end_month SMALLINT,
    end_day SMALLINT,
    ended BOOLEAN NOT NULL DEFAULT FALSE,
    verification_status TEXT NOT NULL DEFAULT 'unverified',
    verified_by TEXT,
    verified_at TIMESTAMPTZ,
    notes TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT artist_relationship_public_id_unique UNIQUE (public_id),
    CONSTRAINT artist_relationship_not_self CHECK (source_artist_id <> target_artist_id),
    CONSTRAINT artist_relationship_type_known CHECK (
        relationship_type IN (
            'member_of',
            'founder_of',
            'leader_of',
            'contributor_to',
            'collaborates_with',
            'side_project_of',
            'backing_band_of',
            'successor_of'
        )
    ),
    CONSTRAINT artist_relationship_symmetric_order CHECK (
        relationship_type <> 'collaborates_with' OR source_artist_id < target_artist_id
    ),
    CONSTRAINT artist_relationship_verification_known CHECK (
        verification_status IN ('unverified', 'verified', 'rejected')
    ),
    CONSTRAINT artist_relationship_start_year_range CHECK (
        start_year IS NULL OR start_year BETWEEN 1800 AND 2200
    ),
    CONSTRAINT artist_relationship_start_month_range CHECK (
        start_month IS NULL OR (start_year IS NOT NULL AND start_month BETWEEN 1 AND 12)
    ),
    CONSTRAINT artist_relationship_start_day_calendar CHECK (
        start_day IS NULL OR (
            start_month IS NOT NULL AND start_day >= 1 AND (
                (start_month IN (1, 3, 5, 7, 8, 10, 12) AND start_day <= 31)
                OR (start_month IN (4, 6, 9, 11) AND start_day <= 30)
                OR (
                    start_month = 2 AND start_day <= CASE
                        WHEN (start_year % 4 = 0 AND start_year % 100 <> 0) OR (start_year % 400 = 0)
                        THEN 29 ELSE 28 END
                )
            )
        )
    ),
    CONSTRAINT artist_relationship_end_year_range CHECK (
        end_year IS NULL OR end_year BETWEEN 1800 AND 2200
    ),
    CONSTRAINT artist_relationship_end_month_range CHECK (
        end_month IS NULL OR (end_year IS NOT NULL AND end_month BETWEEN 1 AND 12)
    ),
    CONSTRAINT artist_relationship_end_day_calendar CHECK (
        end_day IS NULL OR (
            end_month IS NOT NULL AND end_day >= 1 AND (
                (end_month IN (1, 3, 5, 7, 8, 10, 12) AND end_day <= 31)
                OR (end_month IN (4, 6, 9, 11) AND end_day <= 30)
                OR (
                    end_month = 2 AND end_day <= CASE
                        WHEN (end_year % 4 = 0 AND end_year % 100 <> 0) OR (end_year % 400 = 0)
                        THEN 29 ELSE 28 END
                )
            )
        )
    ),
    CONSTRAINT artist_relationship_date_order CHECK (
        start_year IS NULL OR end_year IS NULL OR (
            (end_year, coalesce(end_month, 12), coalesce(end_day, 31))
            >= (start_year, coalesce(start_month, 1), coalesce(start_day, 1))
        )
    ),
    CONSTRAINT artist_relationship_ended_consistency CHECK (
        end_year IS NULL OR ended = TRUE
    ),
    CONSTRAINT artist_relationship_notes_length CHECK (
        notes IS NULL OR char_length(notes) <= 2000
    ),
    CONSTRAINT artist_relationship_verified_by_length CHECK (
        verified_by IS NULL OR char_length(btrim(verified_by)) BETWEEN 1 AND 200
    )
);

-- Full partial-date uniqueness across all supported date components (excluding mutable `ended`).
CREATE UNIQUE INDEX artist_relationship_period_unique
    ON artist_relationship (
        source_artist_id,
        target_artist_id,
        relationship_type,
        start_year,
        start_month,
        start_day,
        end_year,
        end_month,
        end_day
    ) NULLS NOT DISTINCT;

-- Partial covering indexes for deterministic bounded 1-hop verified search expansion.
CREATE INDEX artist_relationship_source_verified_idx
    ON artist_relationship (source_artist_id, target_artist_id)
    WHERE verification_status = 'verified';

CREATE INDEX artist_relationship_target_verified_idx
    ON artist_relationship (target_artist_id, source_artist_id)
    WHERE verification_status = 'verified';

CREATE INDEX artist_relationship_source_all_idx
    ON artist_relationship (source_artist_id);

CREATE INDEX artist_relationship_target_all_idx
    ON artist_relationship (target_artist_id);

CREATE TABLE artist_relationship_evidence (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    relationship_id BIGINT NOT NULL REFERENCES artist_relationship (id) ON DELETE CASCADE,
    source_kind TEXT NOT NULL,
    source_ref TEXT,
    evidence_summary TEXT NOT NULL,
    confidence TEXT,
    recorded_by TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT artist_rel_evidence_source_kind_known CHECK (
        source_kind IN ('admin', 'phase1_candidate_import', 'musicbrainz', 'discogs', 'other')
    ),
    CONSTRAINT artist_rel_evidence_summary_length CHECK (
        char_length(btrim(evidence_summary)) BETWEEN 1 AND 2000
    ),
    CONSTRAINT artist_rel_evidence_source_ref_length CHECK (
        source_ref IS NULL OR char_length(source_ref) <= 500
    ),
    CONSTRAINT artist_rel_evidence_confidence_length CHECK (
        confidence IS NULL OR char_length(confidence) <= 50
    ),
    CONSTRAINT artist_rel_evidence_recorded_by_length CHECK (
        recorded_by IS NULL OR char_length(btrim(recorded_by)) BETWEEN 1 AND 200
    )
);

CREATE INDEX artist_relationship_evidence_rel_idx
    ON artist_relationship_evidence (relationship_id);
