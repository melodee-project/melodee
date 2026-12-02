ALTER TABLE job
    ADD COLUMN storage_volume_id BIGINT REFERENCES storage_volume (id),
    ADD COLUMN correlation_id TEXT,
    ADD CONSTRAINT job_correlation_id_length CHECK (
        correlation_id IS NULL OR char_length(correlation_id) BETWEEN 1 AND 128
    );

CREATE INDEX job_inventory_created_idx ON job (id DESC);
CREATE INDEX job_inventory_state_created_idx ON job (state, id DESC);
CREATE INDEX job_inventory_kind_created_idx ON job (kind, id DESC);
CREATE INDEX job_inventory_volume_idx ON job (storage_volume_id) WHERE storage_volume_id IS NOT NULL;
CREATE INDEX job_schedule_occurrence_job_idx ON job_schedule_occurrence (job_id);
