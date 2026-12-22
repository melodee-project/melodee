-- Explicit native playback presence — occurrence identity, listened time and
-- stale-operation protection (ADR-0105).
--
-- Rows inferred from a stream or a compatibility start notification retain a
-- NULL playback_id/played_ms. An explicit native client supplies a per-track
-- occurrence UUID and cumulative listened milliseconds; the presence row still
-- remains bounded operational state and never creates a listening_event.
--
-- Replaced or cleared occurrences leave a short-lived tombstone so a delayed
-- PUT/DELETE for an old occurrence cannot resurrect its threshold/start write
-- after the device has moved on. The tombstone is not a play or audit record and
-- expires after ten minutes.

ALTER TABLE playback_presence
    ADD COLUMN playback_id UUID,
    ADD COLUMN played_ms BIGINT;

ALTER TABLE playback_presence
    ADD CONSTRAINT playback_presence_played_nonnegative CHECK (
        played_ms IS NULL OR played_ms >= 0
    ),
    ADD CONSTRAINT playback_presence_occurrence_pair CHECK (
        (playback_id IS NULL) = (played_ms IS NULL)
    );

CREATE TABLE playback_presence_tombstone (
    account_id BIGINT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    device_key TEXT NOT NULL,
    playback_id UUID NOT NULL,
    retired_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at TIMESTAMPTZ NOT NULL,
    CONSTRAINT playback_presence_tombstone_pkey
        PRIMARY KEY (account_id, device_key, playback_id),
    CONSTRAINT playback_presence_tombstone_device_key_length CHECK (
        char_length(btrim(device_key)) BETWEEN 1 AND 200
    ),
    CONSTRAINT playback_presence_tombstone_expiry CHECK (expires_at > retired_at)
);

CREATE INDEX playback_presence_tombstone_expiry_idx
    ON playback_presence_tombstone (expires_at);
