-- S2-04 — Optional AIR decision capture.
--
-- AI output is a scoped, candidate-bound judgment stored as metadata; it never
-- authorizes deletion or identity equivalence. Only scalar decisions/evidence
-- references are stored.

CREATE TABLE air_decision (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    candidate_kind TEXT NOT NULL,
    candidate_public_id UUID NOT NULL,
    subject_kind TEXT NOT NULL,
    subject_public_id UUID NOT NULL,
    decision TEXT NOT NULL,
    confidence_basis_points INTEGER NOT NULL,
    reason_code TEXT NOT NULL,
    evidence_ref TEXT,
    model_ref TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    CONSTRAINT air_decision_public_id_unique UNIQUE (public_id),
    CONSTRAINT air_decision_candidate_kind_known CHECK (
        candidate_kind IN ('artist', 'release', 'track')
    ),
    CONSTRAINT air_decision_subject_kind_known CHECK (
        subject_kind IN ('artist', 'release', 'track')
    ),
    CONSTRAINT air_decision_value_known CHECK (
        decision IN ('accept', 'reject', 'abstain')
    ),
    CONSTRAINT air_decision_confidence_range CHECK (
        confidence_basis_points BETWEEN 0 AND 10000
    ),
    CONSTRAINT air_decision_reason_length CHECK (
        char_length(btrim(reason_code)) BETWEEN 1 AND 100
    ),
    CONSTRAINT air_decision_evidence_length CHECK (
        evidence_ref IS NULL OR char_length(evidence_ref) BETWEEN 1 AND 500
    ),
    CONSTRAINT air_decision_model_length CHECK (
        char_length(btrim(model_ref)) BETWEEN 1 AND 200
    )
);

CREATE INDEX air_decision_candidate_idx
    ON air_decision (candidate_kind, candidate_public_id, created_at);
