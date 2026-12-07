-- ADR-0051: the auto-ingest watcher enqueues a release directory only after its
-- content signature is observed unchanged across two consecutive scans.
-- `signature` keeps the accepted (enqueued) signature; the new nullable
-- `seen_signature` column carries the last observed signature so quiescence can
-- be decided independently of whether a job was already accepted. The column is
-- purely additive: older binaries ignore it.
ALTER TABLE auto_ingest_album_state
    ADD COLUMN seen_signature TEXT;

ALTER TABLE auto_ingest_album_state
    ADD CONSTRAINT auto_ingest_seen_signature_hex
    CHECK (seen_signature IS NULL OR seen_signature ~ '^[0-9a-f]{64}$');