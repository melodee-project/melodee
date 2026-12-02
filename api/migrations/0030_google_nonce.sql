-- S3-01 — One-time Google linking nonces.
--
-- The nonce is stored as a digest; it binds an ID token to one authenticated
-- linking attempt and is consumed atomically.

CREATE TABLE auth_google_nonce (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    account_id BIGINT NOT NULL REFERENCES account (id),
    nonce_digest TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    consumed_at TIMESTAMPTZ,
    CONSTRAINT auth_google_nonce_public_id_unique UNIQUE (public_id),
    CONSTRAINT auth_google_nonce_digest_unique UNIQUE (nonce_digest),
    CONSTRAINT auth_google_nonce_digest_shape CHECK (nonce_digest ~ '^[0-9a-f]{64}$'),
    CONSTRAINT auth_google_nonce_expiry_after_creation CHECK (expires_at > created_at)
);

CREATE INDEX auth_google_nonce_account_idx ON auth_google_nonce (account_id, expires_at);
