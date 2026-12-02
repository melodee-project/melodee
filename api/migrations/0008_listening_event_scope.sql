-- S1-05 — Scope client event identity to the listener.
--
-- The S0-04 unique key (listener_namespace, event_namespace, event_value) made
-- two different users' clients collide when they happened to choose the same
-- event id. Event identity is scoped to a listener: a replay by the same listener
-- is one event, while another listener's identical client id is independent.
--
-- Forward-only: the old constraint is dropped and replaced; no data rewrite is
-- needed because the old key is a strict subset of the new one.

ALTER TABLE listening_event
    DROP CONSTRAINT listening_event_identity_unique;

ALTER TABLE listening_event
    ADD CONSTRAINT listening_event_identity_unique
    UNIQUE (listener_namespace, listener_id, event_namespace, event_value);
