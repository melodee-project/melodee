-- Review queue reporting: the administrative queue lists and counts open cases
-- independently of any page. The original `ingestion_review_open_lookup` index is
-- `(state, created_at)`, which does not serve the public-id cursor page or the
-- queue-wide `reason_code` breakdown. These partial indexes keep both reads
-- bounded to open cases without indexing resolved history.

CREATE INDEX ingestion_review_open_id_idx ON ingestion_review (id)
    WHERE state = 'open';

CREATE INDEX ingestion_review_open_reason_idx ON ingestion_review (reason_code)
    WHERE state = 'open';

CREATE INDEX ingestion_review_open_reason_source_idx
    ON ingestion_review (reason_code, source_path)
    WHERE state = 'open';
