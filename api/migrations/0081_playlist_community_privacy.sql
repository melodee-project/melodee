-- DP-02 — Consent-based community rating membership and privacy epochs.
--
-- Consent is explicit, current-account only and false by default. A missing row
-- reads as opted_in=false, revision=0; the first write uses expected revision 0
-- and inserts revision 1. Every consent or account active/disabled transition
-- increments the singleton privacy epoch in the same transaction, and sessions
-- capture the epoch so a later page can reject a stale community result.

CREATE TABLE account_playlist_rating_sharing (
    account_id BIGINT PRIMARY KEY REFERENCES account (id),
    opted_in BOOLEAN NOT NULL DEFAULT false,
    revision BIGINT NOT NULL DEFAULT 1,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT account_playlist_rating_sharing_revision_positive CHECK (revision >= 1)
);

CREATE TABLE playlist_privacy_epoch (
    id SMALLINT PRIMARY KEY,
    revision BIGINT NOT NULL DEFAULT 1,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT playlist_privacy_epoch_singleton CHECK (id = 1),
    CONSTRAINT playlist_privacy_epoch_revision_positive CHECK (revision >= 1)
);

INSERT INTO playlist_privacy_epoch (id, revision) VALUES (1, 1);
