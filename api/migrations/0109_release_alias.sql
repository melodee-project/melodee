-- ADR-0098 — Administrative Release aliases for discovery.
--
-- A Release alias is an alternate name for the same canonical Release. It is
-- discovery metadata only: aliases never resolve, merge or rename identities,
-- and ingestion does not create them. Scope is part of the uniqueness key and
-- listener search applies an explicit scope allowlist.

CREATE TABLE release_alias (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    release_id BIGINT NOT NULL REFERENCES release (id),
    name TEXT NOT NULL,
    name_key TEXT NOT NULL,
    scope TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT release_alias_public_id_unique UNIQUE (public_id),
    CONSTRAINT release_alias_name_length CHECK (char_length(name) BETWEEN 1 AND 1000),
    CONSTRAINT release_alias_name_key_length CHECK (char_length(name_key) BETWEEN 1 AND 4000),
    CONSTRAINT release_alias_scope_length CHECK (char_length(btrim(scope)) BETWEEN 1 AND 200),
    CONSTRAINT release_alias_scoped_unique UNIQUE (release_id, name_key, scope)
);

CREATE INDEX release_alias_lookup ON release_alias (name_key, scope);
