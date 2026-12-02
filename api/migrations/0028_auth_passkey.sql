-- S3-01 — Passkey credential registry and protected auth objects.
--
-- Passkey public-key material is a protected file; PostgreSQL stores only its
-- digest/path reference. Credential ids are opaque lookup strings, never secrets.

CREATE TABLE auth_protected_object (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    account_id BIGINT NOT NULL REFERENCES account (id),
    purpose TEXT NOT NULL,
    content_digest TEXT NOT NULL,
    storage_volume_id BIGINT NOT NULL REFERENCES storage_volume (id),
    relative_path TEXT NOT NULL,
    byte_size BIGINT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    retired_at TIMESTAMPTZ,
    CONSTRAINT auth_protected_object_public_id_unique UNIQUE (public_id),
    CONSTRAINT auth_protected_object_purpose_known CHECK (purpose IN ('passkey')),
    CONSTRAINT auth_protected_object_digest_shape CHECK (content_digest ~ '^[0-9a-f]{64}$'),
    CONSTRAINT auth_protected_object_size_positive CHECK (byte_size > 0)
);

CREATE INDEX auth_protected_object_account_idx ON auth_protected_object (account_id, purpose);

CREATE TABLE auth_passkey_credential (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    account_id BIGINT NOT NULL REFERENCES account (id),
    credential_id TEXT NOT NULL,
    public_key_object_id BIGINT NOT NULL REFERENCES auth_protected_object (id),
    sign_count BIGINT NOT NULL DEFAULT 0,
    transports TEXT,
    aaguid TEXT,
    backed_up BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL,
    last_used_at TIMESTAMPTZ,
    revoked_at TIMESTAMPTZ,
    CONSTRAINT auth_passkey_credential_public_id_unique UNIQUE (public_id),
    CONSTRAINT auth_passkey_credential_id_unique UNIQUE (credential_id),
    CONSTRAINT auth_passkey_credential_id_length CHECK (
        char_length(credential_id) BETWEEN 8 AND 512
    ),
    CONSTRAINT auth_passkey_credential_sign_count_nonnegative CHECK (sign_count >= 0),
    CONSTRAINT auth_passkey_credential_transports_length CHECK (
        transports IS NULL OR char_length(transports) <= 200
    ),
    CONSTRAINT auth_passkey_credential_aaguid_length CHECK (
        aaguid IS NULL OR char_length(aaguid) <= 100
    )
);

CREATE INDEX auth_passkey_credential_account_idx ON auth_passkey_credential (account_id);
