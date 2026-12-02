-- S3-01 — Email-based ordinary account recovery.
--
-- Recovery is a deliberate POST-only one-time link for a verified contact. It
-- revokes existing sessions before issuing a fresh one; only the digest is stored.

ALTER TABLE auth_magic_link DROP CONSTRAINT auth_magic_link_purpose_known;
ALTER TABLE auth_magic_link ADD CONSTRAINT auth_magic_link_purpose_known CHECK (
    purpose IN ('sign_in', 'verify_contact', 'recovery')
);
