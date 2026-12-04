-- 0077: Automatic ingestion cover detection records its own provenance.
--
-- The ingestion pipeline may now attach a conventional cover file or a
-- size-verified embedded picture to a Release that has no current artwork.
-- That origin is neither an operator upload nor a provider fetch, so the
-- artwork source-kind domain gains the explicit value 'auto_ingest'. Existing
-- rows are untouched; every stored source kind remains one of three known,
-- auditable values.

ALTER TABLE artwork
    DROP CONSTRAINT artwork_source_kind_known;

ALTER TABLE artwork
    ADD CONSTRAINT artwork_source_kind_known
    CHECK (source_kind IN ('upload', 'provider', 'auto_ingest'));
