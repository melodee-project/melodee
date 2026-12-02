-- S1-02 — Audio fingerprint evidence (V04).
--
-- The opaque Chromaprint payload is an object on a Storage Volume. This table
-- holds only the small typed summary and the file reference: algorithm and
-- measured version, analysed duration, payload digest/path/size, and the owning
-- immutable media asset. The payload itself, a base64 text blob, is deliberately
-- absent — the absolute storage rule applies to fingerprint payloads too
-- (AGENTS.md; architecture 04 §4; VALIDATION V04/V30).
--
-- Two different assets may legitimately carry the same fingerprint digest (for
-- example the same recording encoded twice). That is *similarity evidence*, not
-- identity: there is no unique constraint on the payload digest and no automatic
-- merge follows from a match.

CREATE TABLE media_fingerprint (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    media_asset_id BIGINT NOT NULL REFERENCES media_asset (id),
    algorithm TEXT NOT NULL,
    algorithm_version TEXT NOT NULL,
    duration_ms BIGINT NOT NULL,
    payload_digest TEXT NOT NULL,
    payload_relative_path TEXT NOT NULL,
    payload_byte_size BIGINT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT media_fingerprint_algorithm_known CHECK (algorithm IN ('chromaprint')),
    CONSTRAINT media_fingerprint_version_length CHECK (
        char_length(btrim(algorithm_version)) BETWEEN 1 AND 200
    ),
    CONSTRAINT media_fingerprint_duration_positive CHECK (duration_ms > 0),
    CONSTRAINT media_fingerprint_digest_shape CHECK (payload_digest ~ '^[0-9a-f]{64}$'),
    CONSTRAINT media_fingerprint_path_length CHECK (
        char_length(btrim(payload_relative_path)) BETWEEN 1 AND 500
    ),
    CONSTRAINT media_fingerprint_payload_size_positive CHECK (payload_byte_size > 0),
    -- One evidence record per asset and algorithm. Re-running the tool must not
    -- accumulate rows; a changed payload is a conflict for review, not an upsert.
    CONSTRAINT media_fingerprint_asset_algorithm_unique UNIQUE (media_asset_id, algorithm)
);

-- Candidate lookup by fingerprint evidence. Ordinary (non-unique) index because a
-- shared digest is expected across encoded variants.
CREATE INDEX media_fingerprint_payload_digest_lookup ON media_fingerprint (payload_digest);
