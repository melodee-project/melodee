-- ADR-0095 — Opt-in public listener profile settings.
--
-- One row per account holds the public visibility switch, the owner-controlled
-- display fields and a stable, non-secret public profile key. The key is a
-- public identifier used in /user/<profile-key>; it is never an authentication
-- credential. No contact address is copied here: the selected public email is a
-- foreign key to an active verified auth_contact, and the public projection
-- joins that row. No binary object is stored.

CREATE TABLE account_public_profile (
    account_id BIGINT PRIMARY KEY REFERENCES account (id) ON DELETE CASCADE,
    profile_key TEXT NOT NULL,
    is_public BOOLEAN NOT NULL DEFAULT FALSE,
    tagline TEXT,
    show_email BOOLEAN NOT NULL DEFAULT FALSE,
    public_email_contact_id BIGINT REFERENCES auth_contact (id) ON DELETE SET NULL,
    website_url TEXT,
    show_website_url BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT account_public_profile_key_unique UNIQUE (profile_key),
    CONSTRAINT account_public_profile_key_shape CHECK (profile_key ~ '^[0-9a-f]{32}$'),
    CONSTRAINT account_public_profile_tagline_length CHECK (
        tagline IS NULL OR char_length(tagline) BETWEEN 1 AND 200
    ),
    CONSTRAINT account_public_profile_website_url_length CHECK (
        website_url IS NULL OR char_length(website_url) BETWEEN 1 AND 500
    ),
    CONSTRAINT account_public_profile_website_url_scheme CHECK (
        website_url IS NULL OR website_url ~* '^https?://'
    )
);

CREATE INDEX account_public_profile_email_contact_idx
    ON account_public_profile (public_email_contact_id)
    WHERE public_email_contact_id IS NOT NULL;

-- Every existing account receives a stable random key and a private profile.
INSERT INTO account_public_profile (account_id, profile_key)
SELECT a.id, replace(gen_random_uuid()::text, '-', '')
FROM account a
ON CONFLICT (account_id) DO NOTHING;

-- Accounts created after this migration receive the same defaults automatically.
CREATE FUNCTION melodee_account_public_profile_default() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO account_public_profile (account_id, profile_key)
    VALUES (NEW.id, replace(gen_random_uuid()::text, '-', ''))
    ON CONFLICT (account_id) DO NOTHING;
    RETURN NEW;
END;
$$;

CREATE TRIGGER account_public_profile_default
    AFTER INSERT ON account
    FOR EACH ROW EXECUTE FUNCTION melodee_account_public_profile_default();

COMMENT ON TABLE account_public_profile IS
    'Owner-controlled public listener profile settings (ADR-0095).';
COMMENT ON COLUMN account_public_profile.profile_key IS
    'Stable 128-bit public profile identifier; not an authentication credential.';
COMMENT ON COLUMN account_public_profile.public_email_contact_id IS
    'Selected active verified contact shown when show_email is true.';
