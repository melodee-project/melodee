-- S3-01 — Contact verification challenges reuse the one-time magic-link table.
--
-- The link purpose now distinguishes sign-in from contact verification. Both are
-- digest-only, expiring and one-time.

ALTER TABLE auth_magic_link DROP CONSTRAINT auth_magic_link_purpose_known;
ALTER TABLE auth_magic_link ADD CONSTRAINT auth_magic_link_purpose_known CHECK (
    purpose IN ('sign_in', 'verify_contact')
);
