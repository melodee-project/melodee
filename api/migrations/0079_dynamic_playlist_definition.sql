-- DP-01 — Dynamic playlist definition metadata and lifecycle.
--
-- Additive only. Existing playlists become personal scope, active and without an
-- explicit result policy, preserving their current native behavior. A result
-- policy is all-or-nothing (`result_order`/`result_max_tracks` together) and is
-- allowed only on dynamic playlists. Non-dynamic kinds keep the active state
-- because this change does not add a static/concert lifecycle.

ALTER TABLE playlist
    ADD COLUMN management_scope TEXT NOT NULL DEFAULT 'personal',
    ADD COLUMN is_active BOOLEAN NOT NULL DEFAULT true,
    ADD COLUMN result_order TEXT,
    ADD COLUMN result_max_tracks INTEGER;

ALTER TABLE playlist
    ADD CONSTRAINT playlist_management_scope_known
        CHECK (management_scope IN ('personal', 'catalog')),
    ADD CONSTRAINT playlist_catalog_is_dynamic
        CHECK (management_scope = 'personal' OR kind = 'dynamic'),
    ADD CONSTRAINT playlist_non_dynamic_is_active
        CHECK (kind = 'dynamic' OR is_active),
    ADD CONSTRAINT playlist_result_policy_pair
        CHECK ((result_order IS NULL) = (result_max_tracks IS NULL)),
    ADD CONSTRAINT playlist_result_order_known
        CHECK (result_order IS NULL OR result_order IN (
            'title_asc', 'title_desc', 'random', 'play_count_desc',
            'last_played_desc', 'rating_desc'
        )),
    ADD CONSTRAINT playlist_result_max_tracks_range
        CHECK (result_max_tracks IS NULL OR result_max_tracks BETWEEN 1 AND 1000),
    ADD CONSTRAINT playlist_result_policy_dynamic_only
        CHECK (kind = 'dynamic' OR (result_order IS NULL AND result_max_tracks IS NULL));

-- Live management lists filter by scope/kind/active and order by the canonical
-- title key; the public id makes the keyset cursor unambiguous.
CREATE INDEX playlist_management_list_idx
    ON playlist (management_scope, kind, is_active, title_key, public_id)
    WHERE retired_at IS NULL;
