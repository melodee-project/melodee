-- ADR-0100: pending work from multiple batches must stay visible while the
-- same owner/purpose is being looked up. Cross-worker serialization is enforced
-- by a lookup lease in the manager, not by discarding admitted targets.
DROP INDEX IF EXISTS artwork_search_active_lookup_unique;
