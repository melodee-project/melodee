-- ADR-0062: extended release edition folding and creation-time normalization.
--
-- Three gaps in the ADR-0058 derivation are closed:
--   1. bracketed `[...]` and trailing ` - <edition>` suffixes are stripped, not
--      only parenthesized `(...)` ones;
--   2. performance markers (live, acoustic, unplugged, concert, tour,
--      soundtrack, ost) stay protected across every delimiter form;
--   3. changing a function used by a stored generated column does not rewrite
--      existing values, so the column is dropped and re-added to recompute the
--      catalog. Editorial locks are unaffected because this is derived identity,
--      not stored user data.
--
-- The creation-time reissue-year relaxation and display-title normalization are
-- applied by `catalog::resolve_or_create_release`, not by this derivation.

DROP INDEX IF EXISTS release_canonical_fold_lookup;
ALTER TABLE release DROP COLUMN IF EXISTS canonical_title_key;

CREATE OR REPLACE FUNCTION melodee_canonical_release_key(input text) RETURNS text
LANGUAGE plpgsql IMMUTABLE PARALLEL SAFE STRICT
AS $fn$
DECLARE
    current text := input;
    previous text;
    pass int := 0;
    suffix text;
    protected text := '\y(live|acoustic|unplugged|concert|tour|soundtrack|ost|remix|mix|dub|edit|demo|instrumental|karaoke|cover|reprise|part|pt|medley|alternate|session|bbc|mtv)\y';
    edition text := '(remaster(ed)?|rl|edition|deluxe|reissue|anniversary|expanded|bonus|version)';
BEGIN
    LOOP
        pass := pass + 1;
        IF pass > 6 THEN
            EXIT;
        END IF;
        previous := current;
        -- Parenthesized decoration, e.g. "(2013 REMASTERED)", "(Deluxe Edition)",
        -- "(1968)", "(3984-15611-0)".
        suffix := substring(current from '\(([^)]*)\)$');
        IF suffix IS NOT NULL THEN
            IF suffix ~* '^ *[0-9]{3,}-[0-9]+-[0-9]+ *$'
               OR (suffix ~* edition AND suffix !~* protected)
               OR (suffix ~* '^ *[0-9]{4}' AND suffix !~* protected) THEN
                current := regexp_replace(current, ' *\([^)]*\)$', '', 'i');
            END IF;
        END IF;
        -- Bracketed decoration, e.g. "[Deluxe Edition]", "[2013 Remastered]".
        suffix := substring(current from '\[([^]]*)\]$');
        IF suffix IS NOT NULL THEN
            IF suffix ~* '^ *[0-9]{3,}-[0-9]+-[0-9]+ *$'
               OR (suffix ~* edition AND suffix !~* protected)
               OR (suffix ~* '^ *[0-9]{4}' AND suffix !~* protected) THEN
                current := regexp_replace(current, ' *\[[^]]*\]$', '', 'i');
            END IF;
        END IF;
        -- Trailing dash-separated decoration, e.g. " - 2013 Remaster",
        -- " - Deluxe Edition". A protected marker anywhere in the segment
        -- suppresses the strip.
        suffix := substring(current from ' *- *([^-]*)$');
        IF suffix IS NOT NULL
           AND suffix ~* edition
           AND suffix !~* protected THEN
            current := regexp_replace(current, ' *- *[^-]*$', '', 'i');
        END IF;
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
    'ADR-0058/ADR-0062: edition-stripped canonical release identity key. Strips trailing parenthesized, bracketed and dash-separated catalog numbers, edition tags and year tags. Never strips performance markers.';

ALTER TABLE release
    ADD COLUMN canonical_title_key TEXT
    GENERATED ALWAYS AS (melodee_canonical_release_key(title_key)) STORED;

COMMENT ON COLUMN release.canonical_title_key IS
    'ADR-0058/ADR-0062: canonical edition-folded identity key derived from title_key. Internal identity only; never exposed on the wire.';

CREATE INDEX release_canonical_fold_lookup
    ON release (canonical_title_key, main_artist_id, release_kind, original_year)
    WHERE retired_at IS NULL;
