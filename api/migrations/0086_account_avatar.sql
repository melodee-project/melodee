-- Account avatars reuse the storage-backed artwork pipeline (ADR-0049).
--
-- An avatar is an `artwork` revision owned by an account public id. The bytes
-- stay on a Storage Volume; the database stores only metadata and a
-- volume-relative path. Adding the owner kind here keeps the existing
-- revision/derivative machinery and its shared-path handling intact.

ALTER TABLE artwork DROP CONSTRAINT artwork_owner_kind_known;
ALTER TABLE artwork ADD CONSTRAINT artwork_owner_kind_known
    CHECK (owner_kind IN ('artist', 'release', 'track', 'playlist', 'account'));
