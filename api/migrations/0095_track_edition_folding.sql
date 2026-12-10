-- ADR-0061: canonical Track title edition-suffix folding.
--
-- Track identity matches on a conservative edition-stripped canonical title key
-- in addition to the raw title_key. Only trailing edition/remaster decoration
-- is stripped; performance and arrangement markers stay distinct (ADR-0007,
-- D09). The vocabulary is deliberately closed so a missed suffix keeps the old
-- behavior instead of risking a false merge.
--
-- Stripped (parenthesized, bracketed or trailing dash-separated):
--   remaster / remastered (+ optional year or "version")
--   master / mastered (+ optional year or "version")
--   reissue (+ optional "version"), bonus track, album version, lp version,
--   original version, 24-bit, hi-res, shm
-- Never stripped: live, acoustic, unplugged, concert, tour, remix, mix, dub,
-- edit, radio edit, extended, demo, instrumental, karaoke, a cappella, cover,
-- reprise, part/pt, medley, alternate, session, bbc, mtv.
--
-- IMMUTABLE so PostgreSQL accepts the expression in the stored generated column;
-- the derivation depends only on its input.

CREATE FUNCTION melodee_canonical_track_key(input text) RETURNS text
LANGUAGE plpgsql IMMUTABLE PARALLEL SAFE STRICT
AS $fn$
DECLARE
    current text := btrim(input);
    previous text;
    pass int := 0;
    edition text := '(?:[0-9]{4} +)?(?:mono|stereo +)?'
                 || '(?:remaster(?:ed)?(?: +version)?|master(?:ed)?(?: +version)?'
                 || '|reissue(?: +version)?|bonus track|album version|lp version'
                 || '|original version|24-bit|hi-res|shm)(?: +[0-9]{4})?';
BEGIN
    LOOP
        pass := pass + 1;
        IF pass > 6 THEN
            EXIT;
        END IF;
        previous := current;
        -- Parenthesized or bracketed edition tag at the end of the key.
        current := regexp_replace(current, ' *\(' || edition || '\)$', '', 'i');
        current := regexp_replace(current, ' *\[' || edition || '\]$', '', 'i');
        -- Dash-separated edition tag at the end of the key.
        current := regexp_replace(current, ' *- *' || edition || '$', '', 'i');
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

COMMENT ON FUNCTION melodee_canonical_track_key(text) IS
    'ADR-0061: conservative Track canonical key. Strips trailing remaster/reissue/bonus/version decoration; never strips performance, arrangement or numbered-part markers.';

ALTER TABLE track
    ADD COLUMN canonical_title_key TEXT
    GENERATED ALWAYS AS (melodee_canonical_track_key(title_key)) STORED;

COMMENT ON COLUMN track.canonical_title_key IS
    'ADR-0061: canonical edition-folded Track identity key derived from title_key. Internal identity only; never exposed on the wire.';

CREATE INDEX track_canonical_fold_lookup
    ON track (canonical_title_key)
    WHERE retired_at IS NULL;
