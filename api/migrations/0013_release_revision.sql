-- S2-01/S2-05 — Conditional Release correction.
--
-- A Release gains a monotonic revision so an editor correction can use optimistic
-- concurrency instead of last-write-wins. Existing rows start at revision 1.

ALTER TABLE release
    ADD COLUMN revision BIGINT NOT NULL DEFAULT 1,
    ADD CONSTRAINT release_revision_positive CHECK (revision >= 1);
