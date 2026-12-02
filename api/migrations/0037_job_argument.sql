-- S2-05 — Bounded scalar job arguments for operational jobs.
--
-- Arguments contain identifiers and policy hints only; no binary payloads. The
-- job row remains the authoritative queue record.

CREATE TABLE job_argument (
    job_id BIGINT PRIMARY KEY REFERENCES job (id) ON DELETE CASCADE,
    payload_json TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT job_argument_payload_size CHECK (octet_length(payload_json) <= 8192)
);
