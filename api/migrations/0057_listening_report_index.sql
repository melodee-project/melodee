-- Listening reports scan the same account/range slice seven times (totals, distinct
-- counts, daily buckets and three charts). A covering index makes those scans
-- index-only and was added after the 600K synthetic benchmark measured a 4.4 s
-- percentile. It stores only scalars already present; no derived duplication.
CREATE INDEX listening_event_report_cover_idx
    ON listening_event (listener_namespace, listener_id, occurred_at DESC, id DESC)
    INCLUDE (qualification, track_id, played_ms);
