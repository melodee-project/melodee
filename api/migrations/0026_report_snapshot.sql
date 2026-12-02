-- S2-06 — Immutable report snapshots.
--
-- A snapshot stores the generated report document as JSON metadata (no binary
-- payloads); it is bounded in size and retained/cleaned separately.

CREATE TABLE report_snapshot (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    kind TEXT NOT NULL,
    generated_at TIMESTAMPTZ NOT NULL,
    dictionary_version INTEGER NOT NULL,
    payload JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT report_snapshot_public_id_unique UNIQUE (public_id),
    CONSTRAINT report_snapshot_kind_known CHECK (
        kind IN ('catalog', 'storage', 'quality', 'jobs', 'providers')
    ),
    CONSTRAINT report_snapshot_version_positive CHECK (dictionary_version >= 1),
    CONSTRAINT report_snapshot_size_bounded CHECK (octet_length(payload::text) <= 2097152)
);

CREATE INDEX report_snapshot_kind_idx ON report_snapshot (kind, generated_at DESC);
