-- Store a concise, human-readable explanation when an artwork search target
-- rejects candidates (for example dimension, aspect ratio, or media type
-- validation failures) so the Admin UI can show why no image was applied.

ALTER TABLE artwork_search_target
    ADD COLUMN IF NOT EXISTS outcome_detail TEXT;
