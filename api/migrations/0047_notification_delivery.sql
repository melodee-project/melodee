-- Bounded operational notification queue. Payloads are sanitized summaries, not
-- provider output or credentials. Dedupe keys make retries restart-safe.
CREATE TABLE notification_delivery (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    event_kind TEXT NOT NULL,
    severity TEXT NOT NULL,
    summary TEXT NOT NULL,
    dedupe_key TEXT,
    state TEXT NOT NULL DEFAULT 'queued',
    attempts INTEGER NOT NULL DEFAULT 0,
    max_attempts INTEGER NOT NULL DEFAULT 3,
    next_attempt_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_error_class TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    sent_at TIMESTAMPTZ,
    CONSTRAINT notification_delivery_public_id_unique UNIQUE (public_id),
    CONSTRAINT notification_delivery_summary_length CHECK (char_length(summary) BETWEEN 1 AND 2000),
    CONSTRAINT notification_delivery_dedupe_length CHECK (
        dedupe_key IS NULL OR char_length(dedupe_key) BETWEEN 1 AND 300
    ),
    CONSTRAINT notification_delivery_state_known CHECK (
        state IN ('queued', 'sending', 'sent', 'failed', 'suppressed')
    ),
    CONSTRAINT notification_delivery_attempts_nonnegative CHECK (attempts >= 0)
);
CREATE UNIQUE INDEX notification_delivery_dedupe_unique
    ON notification_delivery (dedupe_key) WHERE dedupe_key IS NOT NULL;
CREATE INDEX notification_delivery_due_idx ON notification_delivery (state, next_attempt_at);
