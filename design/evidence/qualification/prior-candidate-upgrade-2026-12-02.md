# Previous-candidate schema upgrade — 2026-12-02

The v1.0.0 baseline commit (`6aec18c46a412a7ece6017c5ca7de8226b779757`, the
annotated tag target) was checked out into a disposable worktree and its API
image was built locally (`sha256:f55f56d5e68ae2e9dad6adcb31b62b099399dfbe59880a5628d30ac1a9873b42`,
never published). It applied the baseline migration set to a fresh disposable
PostgreSQL database:

```
melodee-api migrate: applied; 58 migrations current, 0 pending
schema_migration: count=58 max=58
```

The clean candidate API image (`audit-final-2`,
`sha256:216176a5efb8afdc12c4190fc8d86d11a0a9df421552f43a7636017252e83837`)
was then pointed at that baseline database:

```
migrate --check        -> pending 0059 … 0074
migrate                -> applied; 67 migrations current, 0 pending
migrate --check --require-current -> ledger present, 67 applied, 0 pending
schema_migration: count=67 max=74
```

Post-upgrade objects proving the new security/data migrations are present:
`auth_contact.retired_at` (SEC-31), `auth_mail_delivery_state` (SEC-32), and the
three `ingestion_*_invalidates_rollups` triggers (DATA-23). The disposable
database, worktree and baseline image were removed after capture.

Limits: the prior artifact is a locally built baseline image, not a published
release; the upgrade test starts from a baseline schema without owner data.
Publication remains unavailable by assignment policy (PROD-13).
