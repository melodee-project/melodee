-- ADR-0100: one active artwork lookup per owner and purpose across batches and
-- workers. Replacement and fill intents share the same slot; completed,
-- skipped, failed, cancelled and needs-review targets release it.
CREATE UNIQUE INDEX artwork_search_active_lookup_unique
    ON artwork_search_target (owner_kind, owner_public_id, purpose)
    WHERE state IN ('pending', 'running');
