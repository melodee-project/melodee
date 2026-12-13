-- Link an open review case to the canonical Track and Release it concerns.
--
-- A review is usually opened before any Track exists, so the link is nullable
-- and is filled in when the pipeline commits a Track for the same operation,
-- generation and source path. It is evidence for the administrative queue
-- actions (delete the offending Track with the queue item) and never a second
-- source of identity: a Track deletion clears the link with ON DELETE SET NULL,
-- leaving the review resolvable and auditable.

ALTER TABLE ingestion_review
    ADD COLUMN track_id BIGINT REFERENCES track (id) ON DELETE SET NULL,
    ADD COLUMN release_id BIGINT REFERENCES release (id) ON DELETE SET NULL;

CREATE INDEX ingestion_review_track_idx
    ON ingestion_review (track_id) WHERE track_id IS NOT NULL;

CREATE INDEX ingestion_review_release_idx
    ON ingestion_review (release_id) WHERE release_id IS NOT NULL;

COMMENT ON COLUMN ingestion_review.track_id IS
    'Canonical Track this open review case concerns, when one was committed for the same source.';
COMMENT ON COLUMN ingestion_review.release_id IS
    'Canonical Release the reviewed Track belongs to, when known.';
