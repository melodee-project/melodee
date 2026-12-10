-- ADR-0056 / ADR-0059: lineage-aware quality order with the storage-policy
-- target profile.
--
-- The previous function scored the stored *published* format, so a FLAC that
-- was normalized to MP3 320/48k scored as lossy (tier 1) while an incoming raw
-- FLAC scored tier 2 with its raw bitrate/sample rate. Re-ingesting a lossless
-- album therefore always looked "better" than the incumbent and looped
-- (F-01). This function:
--
--   * treats verified_lossless lineage as tier 2 even when the stored format is
--     mp3;
--   * compares every lossless arrival at the canonical post-normalization
--     profile (2, 320 kbps, 48 kHz) because the storage policy publishes
--     non-MP3 to MP3 320 kbps CBR at 48 kHz. Two lossless rips therefore tie
--     and the incumbent wins (ADR-0056 stability rule);
--   * keeps the previous lexicographic bigint order
--     tier * 1e12 + bitrate * 1e6 + sample_rate.
--
-- The old three-argument function is replaced, so callers must pass the
-- lineage (the fold ops script does). The function is intentionally NOT
-- STRICT: a NULL lineage means "unknown", not "return NULL".

DROP FUNCTION IF EXISTS melodee_asset_quality_score(text, integer, integer);

CREATE FUNCTION melodee_asset_quality_score(
    media_format text,
    bitrate_kbps integer,
    sample_rate_hz integer,
    source_lineage text DEFAULT NULL
) RETURNS bigint
LANGUAGE sql IMMUTABLE PARALLEL SAFE
AS $fn$
    SELECT (CASE WHEN source_lineage = 'verified_lossless'
                      OR media_format IN ('flac', 'wav') THEN 2
                 WHEN media_format IN ('mp3', 'm4a', 'ogg', 'opus') THEN 1
                 ELSE 0 END) * 1000000000000
         + CASE WHEN source_lineage = 'verified_lossless'
                     OR media_format IN ('flac', 'wav')
                THEN 320 * 1000000 + 48000
                ELSE COALESCE(bitrate_kbps, 0) * 1000000
                     + COALESCE(sample_rate_hz, 0)
           END;
$fn$;

COMMENT ON FUNCTION melodee_asset_quality_score(text, integer, integer, text) IS
    'ADR-0056/ADR-0059: ADR-0056 quality order (tier, effective bitrate, sample rate) collapsed into one comparable bigint, lossless-lineage aware and capped at the canonical MP3 320/48k post-normalization profile.';
