-- SEC-31 — Supported retirement of an enrolled authentication contact.
--
-- A contact is retired by marking it, not by deleting the row: the address keeps
-- its global uniqueness (another account can never claim a retired address), the
-- owning account can re-enroll the same address later, and pending one-time
-- links that reference the row stay auditable. A retired contact is excluded from
-- every sign-in, recovery, verification and usable-path query, and the retirement
-- transaction consumes the contact's pending links.

ALTER TABLE auth_contact ADD COLUMN retired_at TIMESTAMPTZ;

CREATE INDEX auth_contact_active_account_idx
    ON auth_contact (account_id)
    WHERE retired_at IS NULL;
