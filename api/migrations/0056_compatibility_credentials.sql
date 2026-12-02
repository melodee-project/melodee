-- S5-01/S5-02 — Revocable compatibility credentials for protocol adapters.
--
-- OpenSubsonic/Jellyfin clients need a long-lived per-device credential. The API
-- stores only a SHA-256 digest of a 256-bit generated secret; the secret is shown
-- once at creation. No password is stored in a reversible form and no binary object
-- is involved. Revocation is immediate and account disablement blocks use.

CREATE TABLE compatibility_credential (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    account_id BIGINT NOT NULL REFERENCES account (id),
    protocol TEXT NOT NULL,
    label TEXT NOT NULL,
    secret_digest TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_used_at TIMESTAMPTZ,
    revoked_at TIMESTAMPTZ,
    CONSTRAINT compatibility_credential_public_id_unique UNIQUE (public_id),
    CONSTRAINT compatibility_credential_secret_unique UNIQUE (secret_digest),
    CONSTRAINT compatibility_credential_protocol_known CHECK (
        protocol IN ('subsonic', 'jellyfin')
    ),
    CONSTRAINT compatibility_credential_label_length CHECK (
        char_length(label) BETWEEN 1 AND 100
    ),
    CONSTRAINT compatibility_credential_digest_shape CHECK (
        secret_digest ~ '^[0-9a-f]{64}$'
    )
);

CREATE INDEX compatibility_credential_account_idx
    ON compatibility_credential (account_id, protocol);
