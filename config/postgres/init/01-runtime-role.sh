#!/bin/sh
# Provision the restricted runtime role for the bundled PostgreSQL profile.
#
# The official image's POSTGRES_USER is the cluster bootstrap superuser used only
# for container administration, schema migration and backup/restore. The API
# connects as `melodee_app`, which is not a superuser and cannot create roles,
# databases, replication slots or schema objects. It receives only the DML,
# sequence and function privileges normal runtime operations need.
#
# This script runs once, only when the data directory is initialised. Existing
# installations use the documented credential transition procedure; changing
# this file does not alter an existing role.
set -eu

: "${MELODEE_APP_DB_PASSWORD:?runtime database password is required}"
: "${POSTGRES_DB:?database name is required}"

# Generated passwords are validated as lowercase hex by scripts/system.py, but
# escape single quotes anyway so a manually supplied value cannot break the SQL.
escaped=$(printf '%s' "$MELODEE_APP_DB_PASSWORD" | sed "s/'/''/g")

psql -v ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" <<SQL
DO \$\$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'melodee_app') THEN
    CREATE ROLE melodee_app LOGIN;
  END IF;
END
\$\$;
ALTER ROLE melodee_app WITH LOGIN PASSWORD '$escaped'
  NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
-- The role owns no database and no schema. Normal runtime access is DML only.
REVOKE ALL ON DATABASE "$POSTGRES_DB" FROM melodee_app;
GRANT CONNECT, TEMPORARY ON DATABASE "$POSTGRES_DB" TO melodee_app;
REVOKE CREATE ON SCHEMA public FROM PUBLIC;
GRANT USAGE ON SCHEMA public TO melodee_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO melodee_app;
GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO melodee_app;
GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA public TO melodee_app;
-- Objects created later by the bootstrap/operator role (schema migrations) grant
-- the same runtime privileges automatically.
ALTER DEFAULT PRIVILEGES IN SCHEMA public
  GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO melodee_app;
ALTER DEFAULT PRIVILEGES IN SCHEMA public
  GRANT USAGE, SELECT ON SEQUENCES TO melodee_app;
ALTER DEFAULT PRIVILEGES IN SCHEMA public
  GRANT EXECUTE ON FUNCTIONS TO melodee_app;
SQL

echo "melodee_app runtime role provisioned; bootstrap superuser is not used by the API"
