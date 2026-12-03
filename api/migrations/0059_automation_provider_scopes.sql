-- S3-03/SEC-17 — Provider administration is delegated with its own scope pair.
--
-- Provider circuit administration requires the `admin_providers` capability. A
-- scoped automation credential reaches it only through a provider scope, so
-- holding a catalog/operations scope cannot imply provider authority.

ALTER TABLE auth_automation_scope DROP CONSTRAINT auth_automation_scope_known;
ALTER TABLE auth_automation_scope ADD CONSTRAINT auth_automation_scope_known CHECK (
    scope IN (
        'catalog.read', 'catalog.favorite.write', 'playback.report',
        'reporting.read', 'operations.read', 'operations.write',
        'catalog.admin.read', 'catalog.admin.write',
        'providers.read', 'providers.write'
    )
);
