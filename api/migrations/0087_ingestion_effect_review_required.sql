-- An ingest run that opens review cases while still committing valid
-- per-track effects terminates as `review_required`. The effect table's
-- terminal-outcome check previously rejected that value, so the reporting
-- write failed after the domain commit and the job (and its retries) died
-- with `store.database`, leaving committed releases and unconsumed drop
-- entries (observed during the old-library migration on 2026-12-07).
-- Widen the check to accept the truthful terminal disposition; the
-- publishing outcomes are unchanged.

ALTER TABLE ingestion_effect DROP CONSTRAINT ingestion_effect_terminal_committed;
ALTER TABLE ingestion_effect ADD CONSTRAINT ingestion_effect_terminal_committed
    CHECK (terminal_outcome IN (
        'new_publication', 'equivalent_reused', 'preferred_upgraded',
        'catalog_only_improvement', 'review_required'
    ));