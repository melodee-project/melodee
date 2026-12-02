-- S3-01 — Durable native authentication sessions.
--
-- Tokens are stored only as SHA-256 hex digests. Families are the revocation unit;
-- a replayed rotated token revokes the family. Scalar metadata only.

CREATE TABLE auth_session_family (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    account_id BIGINT NOT NULL REFERENCES account (id),
    method TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    absolute_expiry TIMESTAMPTZ NOT NULL,
    revoked_at TIMESTAMPTZ,
    replay_detected_at TIMESTAMPTZ,
    CONSTRAINT auth_session_family_public_id_unique UNIQUE (public_id),
    CONSTRAINT auth_session_family_expiry_after_creation CHECK (
        absolute_expiry > created_at
    ),
    CONSTRAINT auth_session_family_method_length CHECK (
        char_length(btrim(method)) BETWEEN 1 AND 100
    )
);

CREATE INDEX auth_session_family_account_idx ON auth_session_family (account_id);

CREATE TABLE auth_session (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    family_id BIGINT NOT NULL REFERENCES auth_session_family (id),
    account_id BIGINT NOT NULL REFERENCES account (id),
    token_digest TEXT NOT NULL,
    generation INTEGER NOT NULL,
    state TEXT NOT NULL,
    issued_at TIMESTAMPTZ NOT NULL,
    rotate_at TIMESTAMPTZ NOT NULL,
    absolute_expiry TIMESTAMPTZ NOT NULL,
    state_changed_at TIMESTAMPTZ NOT NULL,
    method TEXT NOT NULL,
    CONSTRAINT auth_session_public_id_unique UNIQUE (public_id),
    CONSTRAINT auth_session_digest_unique UNIQUE (token_digest),
    CONSTRAINT auth_session_digest_shape CHECK (token_digest ~ '^[0-9a-f]{64}$'),
    CONSTRAINT auth_session_generation_nonnegative CHECK (generation >= 0),
    CONSTRAINT auth_session_state_known CHECK (state IN ('active', 'rotated', 'revoked')),
    CONSTRAINT auth_session_family_generation_unique UNIQUE (family_id, generation),
    CONSTRAINT auth_session_times_ordered CHECK (
        rotate_at >= issued_at AND absolute_expiry >= issued_at
    ),
    CONSTRAINT auth_session_method_length CHECK (
        char_length(btrim(method)) BETWEEN 1 AND 100
    )
);

CREATE INDEX auth_session_family_idx ON auth_session (family_id);
CREATE INDEX auth_session_account_idx ON auth_session (account_id, issued_at);
