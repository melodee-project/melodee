-- S2-03 — Persistent provider fetch circuit state.
--
-- Scalar metadata only: host, failure count and cooldown. No provider payloads.

CREATE TABLE provider_circuit (
    host TEXT PRIMARY KEY,
    consecutive_failures INTEGER NOT NULL DEFAULT 0,
    opened_until TIMESTAMPTZ,
    updated_at TIMESTAMPTZ NOT NULL,
    CONSTRAINT provider_circuit_host_length CHECK (char_length(host) BETWEEN 1 AND 255),
    CONSTRAINT provider_circuit_failures_nonnegative CHECK (consecutive_failures >= 0)
);
