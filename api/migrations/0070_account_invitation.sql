-- PROD-01 — One-time account provisioning invitations.
--
-- An administrator provisions an additional account with an explicit initial
-- capability set. The account row is created immediately (so duplicates and
-- revocations are consistent), but the account has no sign-in method until the
-- one-time invitation token is accepted. Only the SHA-256 digest of that token is
-- stored; the raw token is returned exactly once to the inviting administrator
-- and is never logged, persisted in plain text or embedded in a password.
--
-- Invitation lifecycle states are the nullable timestamps:
--   * pending:   consumed_at IS NULL AND cancelled_at IS NULL AND expires_at > now()
--   * expired:   pending but expires_at <= now()
--   * consumed:  consumed_at IS NOT NULL
--   * cancelled: cancelled_at IS NOT NULL
-- At most one non-terminal invitation may exist per account, so duplicate
-- provisioning does not leave orphaned accounts or multiple live secrets.

CREATE TABLE account_invitation (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    account_id BIGINT NOT NULL REFERENCES account (id),
    token_digest TEXT NOT NULL,
    invited_by TEXT NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    consumed_at TIMESTAMPTZ,
    cancelled_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT account_invitation_public_id_unique UNIQUE (public_id),
    CONSTRAINT account_invitation_token_digest_unique UNIQUE (token_digest),
    CONSTRAINT account_invitation_digest_shape CHECK (token_digest ~ '^[0-9a-f]{64}$'),
    CONSTRAINT account_invitation_actor_length CHECK (
        char_length(btrim(invited_by)) BETWEEN 1 AND 200
    ),
    CONSTRAINT account_invitation_terminal_states_exclusive CHECK (
        consumed_at IS NULL OR cancelled_at IS NULL
    )
);

-- One live secret per account.
CREATE UNIQUE INDEX account_invitation_account_pending_unique
    ON account_invitation (account_id)
    WHERE consumed_at IS NULL AND cancelled_at IS NULL;

CREATE INDEX account_invitation_created_lookup
    ON account_invitation (id DESC);

CREATE TABLE account_invitation_capability (
    invitation_id BIGINT NOT NULL REFERENCES account_invitation (id),
    capability TEXT NOT NULL,
    CONSTRAINT account_invitation_capability_primary_key
        PRIMARY KEY (invitation_id, capability),
    CONSTRAINT account_invitation_capability_known CHECK (
        capability IN (
            'admin_jobs', 'admin_catalog', 'admin_storage', 'admin_providers',
            'admin_reports', 'admin_accounts'
        )
    )
);
