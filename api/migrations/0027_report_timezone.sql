-- S2-06 — Explicit report timezone policy.
--
-- Rollups are keyed by the reporting timezone as well as bucket/scope so UTC and
-- local-day reports cannot overwrite each other. Existing rows are UTC.

ALTER TABLE report_rollup ADD COLUMN timezone TEXT NOT NULL DEFAULT 'UTC';
ALTER TABLE report_rollup DROP CONSTRAINT report_rollup_primary_key;
ALTER TABLE report_rollup ADD CONSTRAINT report_rollup_primary_key
    PRIMARY KEY (metric_id, bucket_start, scope, timezone);
CREATE INDEX report_rollup_timezone_idx
    ON report_rollup (timezone, bucket_start, metric_id);
