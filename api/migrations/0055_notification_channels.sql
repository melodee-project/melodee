-- S5-04/D4 — In-app notifications, per-account channel subscriptions and delivery
-- fanout.
--
-- The existing operational queue becomes a channel-aware delivery table. Events are
-- retained as bounded scalar evidence; subscriptions select account recipients,
-- minimum severity and optional event allowlists. Deduplicated events aggregate per
-- recipient/channel instead of flooding the inbox. No binary column is introduced.

CREATE TABLE notification_event (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    event_kind TEXT NOT NULL,
    severity TEXT NOT NULL,
    summary TEXT NOT NULL,
    dedupe_key TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT notification_event_public_id_unique UNIQUE (public_id),
    CONSTRAINT notification_event_severity_known CHECK (
        severity IN ('info', 'warning', 'critical')
    ),
    CONSTRAINT notification_event_summary_length CHECK (
        char_length(summary) BETWEEN 1 AND 2000
    ),
    CONSTRAINT notification_event_dedupe_length CHECK (
        dedupe_key IS NULL OR char_length(dedupe_key) BETWEEN 1 AND 300
    )
);

CREATE INDEX notification_event_dedupe_idx ON notification_event (dedupe_key)
    WHERE dedupe_key IS NOT NULL;

CREATE TABLE notification_subscription (
    account_id BIGINT NOT NULL REFERENCES account (id),
    channel TEXT NOT NULL,
    minimum_severity TEXT NOT NULL DEFAULT 'warning',
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (account_id, channel),
    CONSTRAINT notification_subscription_channel_known CHECK (
        channel IN ('in_app', 'email', 'telegram')
    ),
    CONSTRAINT notification_subscription_severity_known CHECK (
        minimum_severity IN ('info', 'warning', 'critical')
    )
);

-- Normalized event allowlist; an account/channel with no rows receives every event
-- at or above its minimum severity.
CREATE TABLE notification_subscription_event (
    account_id BIGINT NOT NULL,
    channel TEXT NOT NULL,
    event_kind TEXT NOT NULL,
    PRIMARY KEY (account_id, channel, event_kind),
    CONSTRAINT notification_subscription_event_subscription FOREIGN KEY (account_id, channel)
        REFERENCES notification_subscription (account_id, channel) ON DELETE CASCADE,
    CONSTRAINT notification_subscription_event_kind_length CHECK (
        char_length(event_kind) BETWEEN 1 AND 100
    )
);

ALTER TABLE notification_delivery
    ADD COLUMN channel TEXT NOT NULL DEFAULT 'telegram',
    ADD COLUMN account_id BIGINT REFERENCES account (id),
    ADD COLUMN event_id BIGINT REFERENCES notification_event (id),
    ADD COLUMN occurrences INTEGER NOT NULL DEFAULT 1,
    ADD COLUMN last_occurred_at TIMESTAMPTZ,
    ADD COLUMN read_at TIMESTAMPTZ,
    ADD COLUMN recipient TEXT;

ALTER TABLE notification_delivery
    ADD CONSTRAINT notification_delivery_channel_known CHECK (
        channel IN ('in_app', 'email', 'telegram')
    ),
    ADD CONSTRAINT notification_delivery_occurrences_positive CHECK (occurrences >= 1),
    ADD CONSTRAINT notification_delivery_channel_recipient CHECK (
        channel = 'telegram' AND account_id IS NULL
        OR channel IN ('in_app', 'email') AND account_id IS NOT NULL
    ),
    ADD CONSTRAINT notification_delivery_read_only_in_app CHECK (
        read_at IS NULL OR channel = 'in_app'
    ),
    ADD CONSTRAINT notification_delivery_recipient_length CHECK (
        recipient IS NULL OR char_length(recipient) BETWEEN 3 AND 320
    ),
    ADD CONSTRAINT notification_delivery_email_recipient CHECK (
        channel <> 'email' OR recipient IS NOT NULL OR last_error_class IS NOT NULL
    );

DROP INDEX notification_delivery_dedupe_unique;
CREATE UNIQUE INDEX notification_delivery_dedupe_unique
    ON notification_delivery (dedupe_key, channel, COALESCE(account_id, 0))
    WHERE dedupe_key IS NOT NULL;
CREATE INDEX notification_delivery_inbox_idx
    ON notification_delivery (account_id, id DESC) WHERE channel = 'in_app';
CREATE INDEX notification_delivery_email_idx
    ON notification_delivery (state, next_attempt_at) WHERE channel = 'email';
