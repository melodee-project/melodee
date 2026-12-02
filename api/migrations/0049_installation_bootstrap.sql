-- A5 — Fresh-installation bootstrap state.
--
-- A single row (id = 1) records the one-time installation bootstrap lifecycle.
-- The operator issues the challenge from the local binary (`melodee-api
-- bootstrap`); PostgreSQL stores only its SHA-256 digest, so a database read
-- cannot be replayed as a bootstrap credential.
--
-- status:
--   'pending'  — an account exists and a one-time challenge may complete it;
--   'complete' — the challenge was consumed and an interactive session was issued.
--
-- Re-running bootstrap replaces the pending digest (invalidating the previous
-- code) but can never re-open a completed installation that has a verified
-- sign-in path. No binary column is introduced.

CREATE TABLE installation_bootstrap (
    id SMALLINT PRIMARY KEY,
    status TEXT NOT NULL,
    account_id BIGINT REFERENCES account (id),
    challenge_digest TEXT,
    challenge_expires_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    completed_at TIMESTAMPTZ,
    CONSTRAINT installation_bootstrap_singleton CHECK (id = 1),
    CONSTRAINT installation_bootstrap_status_known CHECK (
        status IN ('pending', 'complete')
    ),
    CONSTRAINT installation_bootstrap_digest_shape CHECK (
        challenge_digest IS NULL OR challenge_digest ~ '^[0-9a-f]{64}$'
    ),
    CONSTRAINT installation_bootstrap_pending_has_challenge CHECK (
        status <> 'pending'
        OR (account_id IS NOT NULL
            AND challenge_digest IS NOT NULL
            AND challenge_expires_at IS NOT NULL)
    ),
    CONSTRAINT installation_bootstrap_complete_has_time CHECK (
        status <> 'complete' OR completed_at IS NOT NULL
    )
);
