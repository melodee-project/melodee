-- S3-01 — Verified external identities (Google/passkey/provider contracts).
--
-- The caller must have validated the assertion before linking. One active
-- issuer+subject maps to exactly one account; unlinking is blocked when it would
-- remove the last usable sign-in/recovery path.

CREATE TABLE auth_external_identity (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    account_id BIGINT NOT NULL REFERENCES account (id),
    provider TEXT NOT NULL,
    issuer TEXT NOT NULL,
    subject TEXT NOT NULL,
    linked_at TIMESTAMPTZ NOT NULL,
    last_verified_at TIMESTAMPTZ NOT NULL,
    unlinked_at TIMESTAMPTZ,
    CONSTRAINT auth_external_identity_public_id_unique UNIQUE (public_id),
    CONSTRAINT auth_external_identity_account_subject_unique UNIQUE (account_id, issuer, subject),
    CONSTRAINT auth_external_identity_provider_length CHECK (
        char_length(btrim(provider)) BETWEEN 1 AND 100
    ),
    CONSTRAINT auth_external_identity_issuer_length CHECK (
        char_length(btrim(issuer)) BETWEEN 1 AND 500
    ),
    CONSTRAINT auth_external_identity_subject_length CHECK (
        char_length(btrim(subject)) BETWEEN 1 AND 500
    )
);

CREATE UNIQUE INDEX auth_external_identity_active_subject
    ON auth_external_identity (issuer, subject) WHERE unlinked_at IS NULL;
CREATE INDEX auth_external_identity_account_idx ON auth_external_identity (account_id);
