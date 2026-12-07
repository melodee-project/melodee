-- ADR-0054: artwork role separates the single primary artwork of an owner
-- from additional ingested imagery (legacy multi-image artist/release
-- photos). Additive: default 'primary' preserves every existing row's
-- semantics; extras never replace or retire primary artwork.
ALTER TABLE artwork ADD COLUMN role TEXT NOT NULL DEFAULT 'primary';

ALTER TABLE artwork ADD CONSTRAINT artwork_role_known CHECK (
    role IN ('primary', 'additional')
);

CREATE INDEX artwork_owner_role_idx ON artwork (owner_kind, owner_public_id, role)
    WHERE retired_at IS NULL;