-- Durable runtime-editable operational settings that override startup env
-- values without requiring a container restart (e.g. MELODEE_AUTO_INGEST_PURGE_EXTENSIONS).

CREATE TABLE IF NOT EXISTS runtime_setting (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_by TEXT
);
