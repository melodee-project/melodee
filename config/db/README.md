# External PostgreSQL CA directory

External PostgreSQL installations may require a private certificate authority.
Place the PEM bundle at `config/db/ca.pem` (readable, not world-writable) and use
the matching URL option:

```dotenv
MELODEE_DB_APP_URL=postgresql://melodee_app:...@db.example.test:5432/melodee?sslmode=verify-full&sslrootcert=/etc/melodee-db/ca.pem
MELODEE_DB_ADMIN_URL=postgresql://melodee_admin:...@db.example.test:5432/melodee?sslmode=verify-full&sslrootcert=/etc/melodee-db/ca.pem
```

`config/db` is mounted read-only at `/etc/melodee-db` for the external API,
schema-check and one-shot backup/restore client. Override the host directory with
`MELODEE_DB_TLS_CA_PATH` when needed. Do not place private keys, credentials or
server certificates for the Melodee HTTPS edge here; those belong under
`MELODEE_TLS_PATH`. See [configuration](../../docs/configuration.md).

This directory is intentionally otherwise empty. Do not commit a private CA,
client certificate, private key or credentials to the repository.
