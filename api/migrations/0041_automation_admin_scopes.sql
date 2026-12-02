-- S3-03/C6 — Granular read-only and administrative automation scopes.
--
-- Read-only reporting/operations and catalog-admin reads are separate from
-- mutating administrative scopes. Every admin route still requires the account
-- capability; scopes never grant capabilities.

ALTER TABLE auth_automation_scope DROP CONSTRAINT auth_automation_scope_known;
ALTER TABLE auth_automation_scope ADD CONSTRAINT auth_automation_scope_known CHECK (
    scope IN (
        'catalog.read', 'catalog.favorite.write', 'playback.report',
        'reporting.read', 'operations.read', 'operations.write',
        'catalog.admin.read', 'catalog.admin.write'
    )
);
