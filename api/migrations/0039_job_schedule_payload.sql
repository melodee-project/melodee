-- S2-05 — Optional bounded scalar payload for scheduled jobs.
--
-- Payloads contain identifiers/policy hints only; they are copied into
-- job_argument when the occurrence is enqueued.

ALTER TABLE job_schedule ADD COLUMN payload_json TEXT;
ALTER TABLE job_schedule ADD CONSTRAINT job_schedule_payload_size
    CHECK (payload_json IS NULL OR octet_length(payload_json) <= 8192);
