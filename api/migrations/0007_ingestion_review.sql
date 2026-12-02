-- S1-04 — Bounded review queue for required-field and identity failures.
--
-- A required-field failure is not a crash and not a silent discard: the input is
-- retained as an outstanding review case with a stable reason and the exact
-- missing fields. There is no binary payload here — only scalar metadata and file
-- references. The source file itself stays under source custody.

CREATE TABLE ingestion_review (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    operation_id BIGINT NOT NULL REFERENCES ingestion_operation (id),
    source_generation INTEGER NOT NULL,
    subject TEXT NOT NULL,
    source_path TEXT,
    reason_code TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'open',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    resolved_at TIMESTAMPTZ,
    resolution_note TEXT,
    CONSTRAINT ingestion_review_public_id_unique UNIQUE (public_id),
    CONSTRAINT ingestion_review_subject_length CHECK (char_length(btrim(subject)) BETWEEN 1 AND 500),
    CONSTRAINT ingestion_review_source_path_length CHECK (
        source_path IS NULL OR char_length(source_path) BETWEEN 1 AND 1000
    ),
    CONSTRAINT ingestion_review_reason_length CHECK (char_length(btrim(reason_code)) BETWEEN 1 AND 100),
    CONSTRAINT ingestion_review_state_known CHECK (state IN ('open', 'resolved', 'rejected')),
    CONSTRAINT ingestion_review_note_length CHECK (
        resolution_note IS NULL OR char_length(resolution_note) BETWEEN 1 AND 1000
    ),
    -- One review case per operation generation and subject; a retry replays it.
    CONSTRAINT ingestion_review_identity_unique UNIQUE (
        operation_id, source_generation, subject, reason_code
    )
);

CREATE INDEX ingestion_review_open_lookup ON ingestion_review (state, created_at);

-- The missing required fields are normalized so a review screen can filter them
-- without parsing a message string.
CREATE TABLE ingestion_review_field (
    review_id BIGINT NOT NULL REFERENCES ingestion_review (id) ON DELETE CASCADE,
    field TEXT NOT NULL,
    CONSTRAINT ingestion_review_field_known CHECK (
        field IN (
            'track_title', 'track_number', 'release_title', 'release_year',
            'main_artist', 'track_credits', 'audio', 'duration', 'fingerprint'
        )
    ),
    CONSTRAINT ingestion_review_field_primary_key PRIMARY KEY (review_id, field)
);
