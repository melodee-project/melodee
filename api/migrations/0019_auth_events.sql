-- S3-01 — Compact authentication security events.
--
-- Metadata only: no token payloads, arbitrary request bodies, provider responses or
-- biometric data. Used for credential/session changes and administrative recovery.

CREATE TABLE auth_event (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    account_id BIGINT REFERENCES account (id),
    actor TEXT NOT NULL,
    kind TEXT NOT NULL,
    target TEXT,
    outcome TEXT NOT NULL,
    reason_code TEXT,
    correlation_id TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT auth_event_actor_length CHECK (char_length(btrim(actor)) BETWEEN 1 AND 200),
    CONSTRAINT auth_event_kind_length CHECK (char_length(btrim(kind)) BETWEEN 1 AND 100),
    CONSTRAINT auth_event_outcome_known CHECK (outcome IN ('success', 'denied', 'failure'))
);

CREATE INDEX auth_event_account_idx ON auth_event (account_id, created_at);
CREATE INDEX auth_event_kind_idx ON auth_event (kind, created_at);
