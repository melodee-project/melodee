-- PROD-02 — Optimistic revisions for canonical Artist/Track edits.
--
-- Release correction already carries a monotonic revision (migration 0013). The
-- same conditional-write contract is required for the other canonical identities
-- so a stale editor cannot overwrite another correction. Existing rows start at
-- revision 1; a successful edit increments it in the same transaction that
-- applies the field change and appends the audit row.
--
-- Listener state (favorites, ratings, dislikes, history) and Release membership
-- rows reference the internal identity, so an edit never recreates an Artist or
-- Track and never rewrites those references.

ALTER TABLE artist
    ADD COLUMN revision BIGINT NOT NULL DEFAULT 1,
    ADD CONSTRAINT artist_revision_positive CHECK (revision >= 1);

ALTER TABLE track
    ADD COLUMN revision BIGINT NOT NULL DEFAULT 1,
    ADD CONSTRAINT track_revision_positive CHECK (revision >= 1);
