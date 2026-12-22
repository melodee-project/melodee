-- ADR-0100: shared provider request spacing. The next_request_at reservation is
-- updated atomically so multiple workers honor MusicBrainz's one-request-per-
-- second guidance without a process-local timer.
CREATE TABLE artwork_provider_throttle (
    provider TEXT PRIMARY KEY,
    next_request_at TIMESTAMPTZ NOT NULL,
    CONSTRAINT artwork_provider_throttle_provider_len CHECK (char_length(provider) BETWEEN 1 AND 64)
);
