-- S3-01/A4 — Installation-level one-time nonces for native Google sign-in.
--
-- A native client cannot obtain a nonce from an account-bound endpoint before it
-- knows the account, so the sign-in nonce is account-independent. It is stored as
-- a digest, consumed exactly once, and bounded so a public endpoint cannot grow
-- the table without limit. No binary column is introduced.

CREATE TABLE auth_google_sign_in_nonce (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    nonce_digest TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    consumed_at TIMESTAMPTZ,
    CONSTRAINT auth_google_sign_in_nonce_public_id_unique UNIQUE (public_id),
    CONSTRAINT auth_google_sign_in_nonce_digest_unique UNIQUE (nonce_digest),
    CONSTRAINT auth_google_sign_in_nonce_digest_shape CHECK (nonce_digest ~ '^[0-9a-f]{64}$'),
    CONSTRAINT auth_google_sign_in_nonce_expiry_after_creation CHECK (expires_at > created_at)
);

CREATE INDEX auth_google_sign_in_nonce_expiry_idx ON auth_google_sign_in_nonce (expires_at);
