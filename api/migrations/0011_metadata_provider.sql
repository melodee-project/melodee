-- S2-03 — Local metadata provider snapshots, bounded cache and request budgets.
--
-- Only normalized, validated candidate metadata is cached; raw provider bodies,
-- credentials and binary payloads are never stored. A snapshot activation is a
-- transaction that retires the prior active snapshot only after the replacement
-- file has been validated and checksummed.

CREATE TABLE provider_snapshot (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    provider TEXT NOT NULL,
    snapshot_version TEXT NOT NULL,
    schema_version TEXT NOT NULL,
    checksum_sha256 TEXT NOT NULL,
    source_ref TEXT NOT NULL,
    status TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    activated_at TIMESTAMPTZ,
    retired_at TIMESTAMPTZ,
    CONSTRAINT provider_snapshot_public_id_unique UNIQUE (public_id),
    CONSTRAINT provider_snapshot_provider_length CHECK (
        char_length(btrim(provider)) BETWEEN 1 AND 100
    ),
    CONSTRAINT provider_snapshot_version_length CHECK (
        char_length(btrim(snapshot_version)) BETWEEN 1 AND 100
        AND char_length(btrim(schema_version)) BETWEEN 1 AND 20
    ),
    CONSTRAINT provider_snapshot_checksum_shape CHECK (checksum_sha256 ~ '^[0-9a-f]{64}$'),
    CONSTRAINT provider_snapshot_source_length CHECK (
        char_length(btrim(source_ref)) BETWEEN 1 AND 1000
    ),
    CONSTRAINT provider_snapshot_status_known CHECK (
        status IN ('staging', 'active', 'retired')
    ),
    CONSTRAINT provider_snapshot_retired_time CHECK (
        status <> 'retired' OR retired_at IS NOT NULL
    )
);

CREATE UNIQUE INDEX provider_snapshot_active_unique
    ON provider_snapshot (provider) WHERE status = 'active';

CREATE TABLE provider_cache (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    provider TEXT NOT NULL,
    query_key TEXT NOT NULL,
    snapshot_version TEXT NOT NULL,
    result TEXT NOT NULL,
    negative BOOLEAN NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT provider_cache_identity_unique UNIQUE (provider, query_key, snapshot_version),
    CONSTRAINT provider_cache_query_key_length CHECK (char_length(query_key) = 64),
    CONSTRAINT provider_cache_result_size CHECK (char_length(result) <= 131072),
    CONSTRAINT provider_cache_expiry CHECK (expires_at > created_at)
);

CREATE INDEX provider_cache_expiry_idx ON provider_cache (expires_at);

-- Fixed-window request accounting shared by every worker process. Rows are
-- bounded by the configured window; cleanup removes old windows.
CREATE TABLE provider_budget (
    provider TEXT NOT NULL,
    window_start TIMESTAMPTZ NOT NULL,
    requests INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (provider, window_start),
    CONSTRAINT provider_budget_requests_nonnegative CHECK (requests >= 0)
);
