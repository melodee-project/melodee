-- ADR-0058: canonical release identity with edition-suffix folding.
--
-- Release identity matching uses an edition-stripped canonical title key so
-- remaster/deluxe/year/catalog-number suffixes fold into the canonical
-- release instead of creating duplicate releases (e.g. three releases of
-- Billy Joel, The Stranger, 1977). The vocabulary is deliberately narrow:
-- performance markers (live, acoustic, unplugged, concert, tour) are NOT
-- stripped, because they denote a different recording and release_kind
-- (real/virtual) does not distinguish them.
--
-- The function is the single source of truth for the derivation: the stored
-- column is a generated column over it, and resolution-time matching calls
-- it on the incoming key. Marked IMMUTABLE so PostgreSQL accepts it in the
-- generated-column expression; the derivation depends only on its input.

CREATE FUNCTION melodee_canonical_release_key(input text) RETURNS text
LANGUAGE plpgsql IMMUTABLE PARALLEL SAFE STRICT
AS $fn$
DECLARE
    current text := input;
    previous text;
    pass int := 0;
BEGIN
    LOOP
        pass := pass + 1;
        IF pass > 4 THEN
            EXIT;
        END IF;
        previous := current;
        -- Catalog number leaked from a folder name, e.g. "(3984-15611-0)".
        current := regexp_replace(current, ' *\([0-9]{3,}-[0-9]+-[0-9]+\)$', '', 'i');
        -- Edition/format tags, e.g. "(Deluxe Edition)", "(RL)", "(Expanded Edition)".
        current := regexp_replace(
            current,
            ' *\((remaster(ed)?|rl|edition|deluxe|reissue|anniversary|expanded|bonus|version)[^)]*\)$',
            '', 'i');
        -- Year tags, e.g. "(2013 REMASTERED)", "(1968)".
        current := regexp_replace(current, ' *\([0-9]{4}[^)]*\)$', '', 'i');
        current := btrim(current);
        IF current = previous OR current = '' THEN
            EXIT;
        END IF;
    END LOOP;
    -- A title that is entirely decoration keeps its full key rather than
    -- folding to an empty identity.
    IF current = '' THEN
        RETURN input;
    END IF;
    RETURN current;
END;
$fn$;

COMMENT ON FUNCTION melodee_canonical_release_key(text) IS
    'ADR-0058: edition-stripped canonical release identity key. Strips trailing parenthesized catalog numbers, edition tags and year tags. Never strips performance markers.';

-- ADR-0058: comparable audio quality score preserving the ADR-0056
-- lexicographic order (lossless tier, then bitrate, then sample rate) in one
-- bigint: tier * 1e12 + bitrate * 1e6 + sample_rate. The stored-format
-- vocabulary is bounded by the media_asset format constraint, so m4a is
-- scored lossy here even when the original codec was ALAC (the asset row
-- does not retain the codec); the ingest pipeline remains authoritative for
-- codec-level distinctions.
CREATE FUNCTION melodee_asset_quality_score(
    media_format text,
    bitrate_kbps integer,
    sample_rate_hz integer
) RETURNS bigint
LANGUAGE sql IMMUTABLE PARALLEL SAFE STRICT
AS $fn$
    SELECT (CASE WHEN media_format IN ('flac', 'wav') THEN 2
                 WHEN media_format IN ('mp3', 'm4a', 'ogg', 'opus') THEN 1
                 ELSE 0 END) * 1000000000000
         + COALESCE(bitrate_kbps, 0) * 1000000
         + COALESCE(sample_rate_hz, 0);
$fn$;

COMMENT ON FUNCTION melodee_asset_quality_score(text, integer, integer) IS
    'ADR-0058: ADR-0056 quality order (tier, bitrate, sample rate) collapsed into one comparable bigint.';

ALTER TABLE release
    ADD COLUMN canonical_title_key TEXT
    GENERATED ALWAYS AS (melodee_canonical_release_key(title_key)) STORED;

COMMENT ON COLUMN release.canonical_title_key IS
    'ADR-0058: canonical edition-folded identity key derived from title_key. Internal identity only; never exposed on the wire.';

-- Fold lookup: canonical key inside the identity scope, with the year guard.
CREATE INDEX release_canonical_fold_lookup
    ON release (canonical_title_key, main_artist_id, release_kind, original_year)
    WHERE retired_at IS NULL;