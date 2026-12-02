-- S3-01 — Durable WebAuthn ceremony state.
--
-- Serialized passkey-auth registration/authentication state is short-lived
-- metadata; one active ceremony per account/purpose. Consumed atomically.

CREATE TABLE auth_passkey_ceremony (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    account_id BIGINT NOT NULL REFERENCES account (id),
    purpose TEXT NOT NULL,
    state_json TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    consumed_at TIMESTAMPTZ,
    CONSTRAINT auth_passkey_ceremony_public_id_unique UNIQUE (public_id),
    CONSTRAINT auth_passkey_ceremony_purpose_known CHECK (purpose IN ('register', 'authenticate')),
    CONSTRAINT auth_passkey_ceremony_state_size CHECK (octet_length(state_json) <= 16384),
    CONSTRAINT auth_passkey_ceremony_expiry_after_creation CHECK (expires_at > created_at)
);

CREATE UNIQUE INDEX auth_passkey_ceremony_active
    ON auth_passkey_ceremony (account_id, purpose) WHERE consumed_at IS NULL;
CREATE INDEX auth_passkey_ceremony_expiry_idx ON auth_passkey_ceremony (expires_at);
