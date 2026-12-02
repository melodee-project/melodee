-- S3-01 — One-time email magic links and verified contacts.
--
-- Contacts are account-owned metadata; the email address is needed for delivery
-- and sign-in lookup. Magic-link tokens are stored only as SHA-256 digests and are
-- consumed atomically. Request budgets are shared fixed windows.

CREATE TABLE auth_contact (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    account_id BIGINT NOT NULL REFERENCES account (id),
    kind TEXT NOT NULL,
    address TEXT NOT NULL,
    verified_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT auth_contact_public_id_unique UNIQUE (public_id),
    CONSTRAINT auth_contact_kind_known CHECK (kind IN ('email')),
    CONSTRAINT auth_contact_address_length CHECK (char_length(address) BETWEEN 3 AND 320),
    CONSTRAINT auth_contact_address_lowercase CHECK (address = lower(address)),
    CONSTRAINT auth_contact_address_unique UNIQUE (kind, address)
);

CREATE INDEX auth_contact_account_idx ON auth_contact (account_id);

CREATE TABLE auth_magic_link (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    account_id BIGINT NOT NULL REFERENCES account (id),
    contact_id BIGINT NOT NULL REFERENCES auth_contact (id),
    purpose TEXT NOT NULL,
    token_digest TEXT NOT NULL,
    binding_digest TEXT,
    created_at TIMESTAMPTZ NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    consumed_at TIMESTAMPTZ,
    CONSTRAINT auth_magic_link_public_id_unique UNIQUE (public_id),
    CONSTRAINT auth_magic_link_digest_unique UNIQUE (token_digest),
    CONSTRAINT auth_magic_link_digest_shape CHECK (token_digest ~ '^[0-9a-f]{64}$'),
    CONSTRAINT auth_magic_link_binding_shape CHECK (
        binding_digest IS NULL OR binding_digest ~ '^[0-9a-f]{64}$'
    ),
    CONSTRAINT auth_magic_link_purpose_known CHECK (purpose IN ('sign_in')),
    CONSTRAINT auth_magic_link_expiry_after_creation CHECK (expires_at > created_at)
);

CREATE INDEX auth_magic_link_expiry_idx ON auth_magic_link (expires_at);

CREATE TABLE auth_request_budget (
    scope TEXT NOT NULL,
    budget_key TEXT NOT NULL,
    window_start TIMESTAMPTZ NOT NULL,
    requests INTEGER NOT NULL,
    CONSTRAINT auth_request_budget_primary_key PRIMARY KEY (scope, budget_key, window_start),
    CONSTRAINT auth_request_budget_requests_nonnegative CHECK (requests >= 0)
);
