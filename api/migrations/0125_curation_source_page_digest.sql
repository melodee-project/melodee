-- Remember the last successfully inspected source page so scheduled checks can
-- distinguish a cosmetic conditional miss from a genuinely changed document.
ALTER TABLE curation_source
    ADD COLUMN last_content_digest TEXT;
