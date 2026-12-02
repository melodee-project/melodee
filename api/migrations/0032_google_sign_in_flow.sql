-- S3-01 — Google sign-in flows for already-linked identities.
--
-- Sign-in flows are not bound to an account. They may only issue a session when
-- the provider subject is already linked; no account is created or joined by
-- email.

ALTER TABLE auth_google_flow ALTER COLUMN account_id DROP NOT NULL;
ALTER TABLE auth_google_flow ADD COLUMN purpose TEXT NOT NULL DEFAULT 'link';
ALTER TABLE auth_google_flow ADD CONSTRAINT auth_google_flow_purpose_known
    CHECK (purpose IN ('link', 'sign_in'));
