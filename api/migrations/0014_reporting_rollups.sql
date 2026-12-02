-- S2-06 — Idempotent report rollups and coverage.
--
-- One row per metric, UTC day bucket and scope. Recomputing a bucket replaces the
-- row transactionally; the dictionary version and source watermark travel with
-- the value so a consumer can distinguish current, stale and missing data.

CREATE TABLE report_rollup (
    metric_id TEXT NOT NULL,
    bucket_start DATE NOT NULL,
    scope TEXT NOT NULL DEFAULT 'all',
    value BIGINT NOT NULL,
    sample_count BIGINT NOT NULL DEFAULT 0,
    dictionary_version INTEGER NOT NULL,
    coverage TEXT NOT NULL,
    computed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    source_watermark TIMESTAMPTZ,
    CONSTRAINT report_rollup_primary_key PRIMARY KEY (metric_id, bucket_start, scope),
    CONSTRAINT report_rollup_metric_length CHECK (
        char_length(btrim(metric_id)) BETWEEN 1 AND 200
    ),
    CONSTRAINT report_rollup_scope_length CHECK (char_length(btrim(scope)) BETWEEN 1 AND 200),
    CONSTRAINT report_rollup_value_nonnegative CHECK (value >= 0),
    CONSTRAINT report_rollup_samples_nonnegative CHECK (sample_count >= 0),
    CONSTRAINT report_rollup_version_positive CHECK (dictionary_version >= 1),
    CONSTRAINT report_rollup_coverage_known CHECK (
        coverage IN ('complete', 'partial', 'missing')
    )
);

CREATE INDEX report_rollup_bucket_idx ON report_rollup (bucket_start, metric_id);
