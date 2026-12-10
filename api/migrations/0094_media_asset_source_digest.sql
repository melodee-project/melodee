-- ADR-0060: pre-normalization source digest tracking for exact-byte reuse.
--
-- `media_asset.content_digest` is the digest of the *published* bytes. For a
-- non-MP3 source normalized to MP3 320/48k, that is the transcoded object's
-- digest, not the inbound source's digest, so a re-import of identical FLAC/WAV
-- bytes always missed `digest_owners` and repeated decode + FFmpeg work.
--
-- This relation records the verified pre-normalization source digest against the
-- committed asset. It is derived evidence: it stores digest text and a foreign
-- key only, never binary content, and it cascades when the asset is deleted.
-- A source file whose digest equals the published digest (a preserved MP3) does
-- not need a row; the existing content_digest lookup already covers it.

CREATE TABLE media_asset_source_digest (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    media_asset_id BIGINT NOT NULL REFERENCES media_asset (id) ON DELETE CASCADE,
    digest_algorithm TEXT NOT NULL,
    source_digest TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT media_asset_source_digest_unique
        UNIQUE (media_asset_id, digest_algorithm, source_digest),
    CONSTRAINT media_asset_source_digest_algorithm_length
        CHECK (char_length(digest_algorithm) BETWEEN 1 AND 40),
    CONSTRAINT media_asset_source_digest_shape
        CHECK (source_digest ~ '^[0-9a-f]{64}$')
);

CREATE INDEX media_asset_source_digest_lookup
    ON media_asset_source_digest (digest_algorithm, source_digest);

COMMENT ON TABLE media_asset_source_digest IS
    'ADR-0060: verified pre-normalization source digests associated with a published media asset. Derived lookup evidence only; no binary content.';
