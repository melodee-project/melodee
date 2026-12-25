-- ADR-0106 — maintained missing-reference aggregate for the consolidated report.
--
-- The report previously recomputed counts and minimum ranks from every
-- observation, entry and target on demand. This table is rebuilt by collection
-- reconciliation and is intentionally not a second source of truth: each
-- reconcile transaction replaces the active edition rows for that Curation.

CREATE TABLE curation_missing_summary (
    reference_id BIGINT NOT NULL REFERENCES curation_reference (id) ON DELETE CASCADE,
    curation_id BIGINT NOT NULL REFERENCES curation (id) ON DELETE CASCADE,
    edition_id BIGINT NOT NULL REFERENCES curation_edition (id) ON DELETE CASCADE,
    occurrences BIGINT NOT NULL,
    best_rank INTEGER,
    CONSTRAINT curation_missing_summary_occurrences_positive CHECK (occurrences > 0),
    CONSTRAINT curation_missing_summary_unique UNIQUE (reference_id, curation_id, edition_id)
);

CREATE INDEX curation_missing_summary_reference_idx
    ON curation_missing_summary (reference_id);
