-- ADR-0100: at most one running lookup per owner and purpose. Pending targets
-- from other batches remain visible and are claimed after this one finishes.
-- The manager's provider work no longer holds a database transaction open.
CREATE UNIQUE INDEX artwork_search_running_lookup_unique
    ON artwork_search_target (owner_kind, owner_public_id, purpose)
    WHERE state = 'running';
