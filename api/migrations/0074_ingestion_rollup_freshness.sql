-- DATA-23 — Materialized ingestion rollups must not hide a later committed
-- effect/attempt/review change behind the bounded freshness window.
--
-- Any mutation of the source facts invalidates the materialized ingestion
-- rollups. The next report read recomputes the requested range; reads with no
-- source change keep serving the materialized rows.

CREATE FUNCTION invalidate_ingestion_rollups() RETURNS trigger AS $$
BEGIN
    UPDATE report_rollup
       SET computed_at = to_timestamp(0)
     WHERE metric_id LIKE 'ingestion.%';
    RETURN NULL;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER ingestion_effect_invalidates_rollups
    AFTER INSERT OR UPDATE OR DELETE ON ingestion_effect
    FOR EACH STATEMENT EXECUTE FUNCTION invalidate_ingestion_rollups();

CREATE TRIGGER ingestion_attempt_invalidates_rollups
    AFTER INSERT OR UPDATE OR DELETE ON ingestion_attempt
    FOR EACH STATEMENT EXECUTE FUNCTION invalidate_ingestion_rollups();

CREATE TRIGGER ingestion_review_invalidates_rollups
    AFTER INSERT OR UPDATE OR DELETE ON ingestion_review
    FOR EACH STATEMENT EXECUTE FUNCTION invalidate_ingestion_rollups();
