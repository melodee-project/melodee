-- S3-03/SEC-20 — Listener-state automation scopes for device-grant credentials.
--
-- Playlists, listening history, notifications, shares and user-state import or
-- export belong to the owning account. A device credential reaches them only
-- through the listener scopes; administrative scopes do not imply them.

ALTER TABLE auth_automation_scope DROP CONSTRAINT auth_automation_scope_known;
ALTER TABLE auth_automation_scope ADD CONSTRAINT auth_automation_scope_known CHECK (
    scope IN (
        'catalog.read', 'catalog.favorite.write', 'playback.report',
        'reporting.read', 'operations.read', 'operations.write',
        'catalog.admin.read', 'catalog.admin.write',
        'providers.read', 'providers.write',
        'listener.read', 'listener.write'
    )
);
