-- 0098: The current-artwork uniqueness narrows to the primary role (ADR-0066,
-- implementing the ADR-0054 role model).
--
-- Migration 0020's `artwork_current_owner_idx` enforced at most one non-retired
-- artwork row per owner regardless of role. It predates the `role` column: under
-- ADR-0054 the primary artwork is single per owner (a primary import retires the
-- previous primary) while `additional` gallery imagery accumulates per owner,
-- deduplicated by owner + role + content digest. As written, the index made any
-- additional artwork import fail with a unique-constraint violation as soon as
-- the owner already held a current row, so automatic gallery attachment could
-- never persist a second image for an owner.
--
-- Forward-only. The index is recreated scoped to `role = 'primary'`: exactly one
-- current primary per owner stays enforced, and multiple non-retired additional
-- rows per owner become possible. Existing rows satisfy the scoped index — the
-- previous index guaranteed at most one current row per owner, which subsumes
-- the primary-role uniqueness this index enforces.

DROP INDEX artwork_current_owner_idx;

CREATE UNIQUE INDEX artwork_current_owner_idx ON artwork (owner_kind, owner_public_id)
    WHERE retired_at IS NULL AND role = 'primary';
