-- S3-01 — Browser authorization-code flow state for Google account linking.
--
-- State and nonce are stored as digests. The PKCE verifier lives only in an
-- HttpOnly browser cookie, never in the database or logs.

CREATE TABLE auth_google_flow (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    account_id BIGINT NOT NULL REFERENCES account (id),
    state_digest TEXT NOT NULL,
    nonce_digest TEXT NOT NULL,
    redirect_uri TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    consumed_at TIMESTAMPTZ,
    CONSTRAINT auth_google_flow_public_id_unique UNIQUE (public_id),
    CONSTRAINT auth_google_flow_state_unique UNIQUE (state_digest),
    CONSTRAINT auth_google_flow_state_shape CHECK (state_digest ~ '^[0-9a-f]{64}$'),
    CONSTRAINT auth_google_flow_nonce_shape CHECK (nonce_digest ~ '^[0-9a-f]{64}$'),
    CONSTRAINT auth_google_flow_redirect_length CHECK (char_length(redirect_uri) BETWEEN 1 AND 2000),
    CONSTRAINT auth_google_flow_expiry_after_creation CHECK (expires_at > created_at)
);

CREATE INDEX auth_google_flow_expiry_idx ON auth_google_flow (expires_at);
