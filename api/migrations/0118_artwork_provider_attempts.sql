-- Durable per-provider reasons for each artwork search target. The target keeps
-- the winning provider and final outcome; these rows retain every provider
-- outcome (no match, no identity, not ready, deferred, failed, budget or
-- credential block) observed while the target was processed.
CREATE TABLE artwork_provider_attempt (
    id BIGSERIAL PRIMARY KEY,
    target_id BIGINT NOT NULL REFERENCES artwork_search_target(id) ON DELETE CASCADE,
    provider TEXT NOT NULL,
    outcome TEXT NOT NULL,
    code TEXT,
    retry_after_ms BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX artwork_provider_attempt_target_idx
    ON artwork_provider_attempt (target_id, id);
