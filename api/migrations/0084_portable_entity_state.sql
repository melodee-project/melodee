-- Portable entity listener state (ADR-0041).
--
-- Extends the portable import plan and unresolved-reference ledger to Artist and
-- Release favorite/rating facts. Existing rows remain Track rows: entity_kind
-- defaults to 'track' and the resolution/target columns are nullable.

ALTER TABLE user_state_import_item
    ADD COLUMN target_artist_id BIGINT REFERENCES artist (id),
    ADD COLUMN target_release_id BIGINT REFERENCES release (id);

ALTER TABLE user_state_import_item
    DROP CONSTRAINT user_state_import_item_kind_known;

ALTER TABLE user_state_import_item
    ADD CONSTRAINT user_state_import_item_kind_known CHECK (
        kind IN ('favorite', 'rating', 'dislike', 'history_event', 'history_summary',
                 'playlist', 'preference', 'artist_favorite', 'artist_rating',
                 'release_favorite', 'release_rating')
    );

ALTER TABLE user_state_import_item
    ADD CONSTRAINT user_state_import_item_one_target CHECK (
        (target_track_id IS NOT NULL)::integer
        + (target_artist_id IS NOT NULL)::integer
        + (target_release_id IS NOT NULL)::integer <= 1
    );

ALTER TABLE user_state_unresolved
    ADD COLUMN entity_kind TEXT NOT NULL DEFAULT 'track',
    ADD COLUMN resolved_artist_id BIGINT REFERENCES artist (id),
    ADD COLUMN resolved_release_id BIGINT REFERENCES release (id);

ALTER TABLE user_state_unresolved
    ADD CONSTRAINT user_state_unresolved_entity_kind_known CHECK (
        entity_kind IN ('track', 'artist', 'release')
    );

ALTER TABLE user_state_unresolved
    ADD CONSTRAINT user_state_unresolved_one_resolution CHECK (
        (resolved_track_id IS NOT NULL)::integer
        + (resolved_artist_id IS NOT NULL)::integer
        + (resolved_release_id IS NOT NULL)::integer <= 1
    );

ALTER TABLE user_state_unresolved
    DROP CONSTRAINT user_state_unresolved_unique;

ALTER TABLE user_state_unresolved
    ADD CONSTRAINT user_state_unresolved_unique UNIQUE (
        account_id, source_namespace, source_instance, entity_kind, legacy_ref
    );
