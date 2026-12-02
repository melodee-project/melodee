-- S3-01 — Discoverable passkey sign-in ceremony state.
--
-- State is keyed by an HttpOnly cookie token digest and is not bound to an
-- account; the account is resolved only after assertion verification.

CREATE TABLE auth_passkey_sign_in (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    state_digest TEXT NOT NULL,
    state_json TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    consumed_at TIMESTAMPTZ,
    CONSTRAINT auth_passkey_sign_in_public_id_unique UNIQUE (public_id),
    CONSTRAINT auth_passkey_sign_in_state_unique UNIQUE (state_digest),
    CONSTRAINT auth_passkey_sign_in_state_shape CHECK (state_digest ~ '^[0-9a-f]{64}$'),
    CONSTRAINT auth_passkey_sign_in_state_size CHECK (octet_length(state_json) <= 16384),
    CONSTRAINT auth_passkey_sign_in_expiry_after_creation CHECK (expires_at > created_at)
);

CREATE INDEX auth_passkey_sign_in_expiry_idx ON auth_passkey_sign_in (expires_at);
