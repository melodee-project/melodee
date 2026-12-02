-- SEC-05 — Track fresh authentication evidence separately from token issuance.
--
-- `created_at` records when the family was created; `reauthenticated_at` records
-- a later genuine step-up (a verified passkey assertion). Rotation and refresh
-- never touch either, so a refreshed credential is not fresh proof of identity.

ALTER TABLE auth_session_family ADD COLUMN reauthenticated_at TIMESTAMPTZ;

ALTER TABLE auth_session_family ADD CONSTRAINT auth_session_family_reauthenticated_after_creation
    CHECK (reauthenticated_at IS NULL OR reauthenticated_at >= created_at);
