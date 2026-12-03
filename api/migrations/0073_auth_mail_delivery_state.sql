-- SEC-28 — Bounded, redacted authentication-mail delivery health.
--
-- Exactly one state row exists. Recording a delivery outcome updates that row;
-- there is no per-message event history, recipient address, token, URL or relay
-- credential. A successful delivery timestamps the last success (which clears the
-- degraded comparison); a failure stores only a stable reason code, the delivery
-- purpose and the failure time.

CREATE TABLE auth_mail_delivery_state (
    singleton BOOLEAN PRIMARY KEY DEFAULT TRUE,
    last_success_at TIMESTAMPTZ,
    last_failure_at TIMESTAMPTZ,
    last_failure_reason TEXT,
    last_failure_operation TEXT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT auth_mail_delivery_state_singleton CHECK (singleton),
    CONSTRAINT auth_mail_delivery_reason_length CHECK (
        last_failure_reason IS NULL OR char_length(last_failure_reason) BETWEEN 1 AND 80
    ),
    CONSTRAINT auth_mail_delivery_operation_length CHECK (
        last_failure_operation IS NULL OR char_length(last_failure_operation) BETWEEN 1 AND 40
    )
);

INSERT INTO auth_mail_delivery_state (singleton) VALUES (TRUE);
