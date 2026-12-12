-- ADR-0069: full Track metadata editing.
--
-- The Track editor exposes the fields that have no other canonical owner:
-- a sort title, a free-text comment and an optional BPM. Album, album artist
-- and year stay on the Release; track/disc number stay on the Release
-- Membership; artist and composer stay in structured credits. No ID3 column is
-- duplicated here.
--
-- Empty text is stored as NULL so "unset" remains distinct from an empty value.
-- The Track field-lock vocabulary grows with the new editable fields so an
-- editorial lock can protect them exactly like the title.

ALTER TABLE track
    ADD COLUMN sort_title TEXT,
    ADD COLUMN comment TEXT,
    ADD COLUMN bpm SMALLINT,
    ADD CONSTRAINT track_sort_title_length CHECK (
        sort_title IS NULL OR char_length(btrim(sort_title)) BETWEEN 1 AND 1000
    ),
    ADD CONSTRAINT track_comment_length CHECK (
        comment IS NULL OR char_length(comment) BETWEEN 1 AND 4000
    ),
    ADD CONSTRAINT track_bpm_range CHECK (bpm IS NULL OR bpm BETWEEN 1 AND 1000);

ALTER TABLE track_field_lock
    DROP CONSTRAINT track_field_lock_field_known;
ALTER TABLE track_field_lock
    ADD CONSTRAINT track_field_lock_field_known CHECK (
        field IN ('title', 'track_artist_credits', 'sort_title', 'comment', 'bpm')
    );

COMMENT ON COLUMN track.sort_title IS
    'ADR-0069: optional editorial sort title for ID3-style display; NULL when unset.';
COMMENT ON COLUMN track.comment IS
    'ADR-0069: optional bounded editorial comment projected into file tags; NULL when unset.';
COMMENT ON COLUMN track.bpm IS
    'ADR-0069: optional editorial beats-per-minute value projected into file tags.';
