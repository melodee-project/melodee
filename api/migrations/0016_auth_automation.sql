-- S3-01/S3-03 — Scoped automation credentials.
--
-- A scoped token is an independent credential for scripts/CLI; it is not a
-- session family and cannot be used to mint another token or to administer the
-- system in this iteration. Only the digest is stored. Scopes are a controlled
-- vocabulary, and a token is invalid without at least one scope.

CREATE TABLE auth_automation_token (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    account_id BIGINT NOT NULL REFERENCES account (id),
    name TEXT NOT NULL,
    purpose TEXT NOT NULL,
    token_digest TEXT NOT NULL,
    created_by TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    revoked_at TIMESTAMPTZ,
    last_used_at TIMESTAMPTZ,
    CONSTRAINT auth_automation_token_public_id_unique UNIQUE (public_id),
    CONSTRAINT auth_automation_token_digest_unique UNIQUE (token_digest),
    CONSTRAINT auth_automation_token_digest_shape CHECK (token_digest ~ '^[0-9a-f]{64}$'),
    CONSTRAINT auth_automation_token_name_length CHECK (
        char_length(btrim(name)) BETWEEN 1 AND 200
    ),
    CONSTRAINT auth_automation_token_purpose_length CHECK (
        char_length(btrim(purpose)) BETWEEN 1 AND 500
    ),
    CONSTRAINT auth_automation_token_expiry_after_creation CHECK (expires_at > created_at),
    CONSTRAINT auth_automation_token_created_by_length CHECK (
        char_length(btrim(created_by)) BETWEEN 1 AND 200
    )
);

CREATE INDEX auth_automation_token_account_idx ON auth_automation_token (account_id);

CREATE TABLE auth_automation_scope (
    token_id BIGINT NOT NULL REFERENCES auth_automation_token (id) ON DELETE CASCADE,
    scope TEXT NOT NULL,
    CONSTRAINT auth_automation_scope_known CHECK (
        scope IN (
            'catalog.read', 'catalog.favorite.write', 'playback.report'
        )
    ),
    PRIMARY KEY (token_id, scope)
);
