-- Public share playback authorization (D3 remediation).
--
-- A metadata open consumes the documented use budget and starts one bounded
-- playback-authorization window for that share. Streaming checks this window,
-- not the metadata-use counter, so a one-use link can actually play its content.
-- The window is time-bounded, revoked with the share and renewed only by a new
-- metadata open (which consumes the budget); ranges never consume a use.

ALTER TABLE public_share
    ADD COLUMN playback_authorized_at TIMESTAMPTZ;
