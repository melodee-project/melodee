-- Now Playing — live playback presence inferred from scrobble start notifications
-- and verified Track duration.
--
-- This is bounded operational state, not a second Catalog, listening history or
-- play fact: `listening_event` remains the authoritative qualified-play record.
-- A row says one account/device most recently reported starting (or continuing)
-- a Track and has not reported a stop. The row is keyed by account/device, is
-- overwritten by the next playback on that device and expires from read results
-- once the remaining duration plus a grace window has elapsed. No binary object
-- is stored and no display name is copied from the Catalog.

CREATE TABLE playback_presence (
    account_id BIGINT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    device_key TEXT NOT NULL,
    device_label TEXT,
    client_name TEXT,
    protocol TEXT NOT NULL,
    track_id BIGINT NOT NULL REFERENCES track (id) ON DELETE CASCADE,
    position_ms BIGINT NOT NULL DEFAULT 0,
    started_at TIMESTAMPTZ NOT NULL,
    last_seen_at TIMESTAMPTZ NOT NULL,
    state TEXT NOT NULL DEFAULT 'playing',
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT playback_presence_pkey PRIMARY KEY (account_id, device_key),
    CONSTRAINT playback_presence_device_key_length CHECK (
        char_length(btrim(device_key)) BETWEEN 1 AND 200
    ),
    CONSTRAINT playback_presence_device_label_length CHECK (
        device_label IS NULL OR char_length(btrim(device_label)) BETWEEN 1 AND 200
    ),
    CONSTRAINT playback_presence_client_name_length CHECK (
        client_name IS NULL OR char_length(btrim(client_name)) BETWEEN 1 AND 200
    ),
    CONSTRAINT playback_presence_protocol_known CHECK (
        protocol IN ('native_api', 'opensubsonic', 'jellyfin')
    ),
    CONSTRAINT playback_presence_position_nonnegative CHECK (position_ms >= 0),
    CONSTRAINT playback_presence_state_known CHECK (state IN ('playing', 'paused')),
    CONSTRAINT playback_presence_seen_after_start CHECK (last_seen_at >= started_at)
);

CREATE INDEX playback_presence_last_seen_idx
    ON playback_presence (last_seen_at);

CREATE INDEX playback_presence_account_idx
    ON playback_presence (account_id, last_seen_at);
