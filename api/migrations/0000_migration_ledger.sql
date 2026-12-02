-- Migration ledger created by the Melodee migration runner itself (not a
-- versioned migration). The checksum is hexadecimal text, not a binary column:
-- the absolute storage rule forbids BYTEA/objects even in our own bookkeeping.
CREATE TABLE IF NOT EXISTS schema_migration (
    version BIGINT PRIMARY KEY,
    description TEXT NOT NULL,
    checksum_sha256 TEXT NOT NULL,
    applied_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT schema_migration_description_length CHECK (
        char_length(btrim(description)) BETWEEN 1 AND 200
    ),
    CONSTRAINT schema_migration_checksum_shape CHECK (
        checksum_sha256 ~ '^[0-9a-f]{64}$'
    )
);
