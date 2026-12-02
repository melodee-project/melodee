-- S3-03 — Headless CLI device authorization grant.
--
-- Device codes and user codes are stored only as digests. Approval is performed
-- by an authenticated recent session; the token endpoint issues a normal scoped
-- automation credential exactly once.

CREATE TABLE auth_device_code (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    device_code_digest TEXT NOT NULL,
    user_code_digest TEXT NOT NULL,
    client_id TEXT NOT NULL,
    account_id BIGINT REFERENCES account (id),
    status TEXT NOT NULL DEFAULT 'pending',
    created_at TIMESTAMPTZ NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    interval_seconds INTEGER NOT NULL,
    last_polled_at TIMESTAMPTZ,
    approved_at TIMESTAMPTZ,
    consumed_at TIMESTAMPTZ,
    CONSTRAINT auth_device_code_public_id_unique UNIQUE (public_id),
    CONSTRAINT auth_device_code_digest_unique UNIQUE (device_code_digest),
    CONSTRAINT auth_device_code_user_digest_unique UNIQUE (user_code_digest),
    CONSTRAINT auth_device_code_status_known
        CHECK (status IN ('pending', 'approved', 'denied', 'consumed', 'expired')),
    CONSTRAINT auth_device_code_expiry_after_creation CHECK (expires_at > created_at),
    CONSTRAINT auth_device_code_interval_range CHECK (interval_seconds BETWEEN 1 AND 60),
    CONSTRAINT auth_device_code_user_digest_shape CHECK (user_code_digest ~ '^[0-9a-f]{64}$'),
    CONSTRAINT auth_device_code_device_digest_shape CHECK (device_code_digest ~ '^[0-9a-f]{64}$')
);

CREATE INDEX auth_device_code_expiry_idx ON auth_device_code (expires_at);

CREATE TABLE auth_device_scope (
    device_id BIGINT NOT NULL REFERENCES auth_device_code (id) ON DELETE CASCADE,
    scope TEXT NOT NULL,
    CONSTRAINT auth_device_scope_primary_key PRIMARY KEY (device_id, scope)
);
