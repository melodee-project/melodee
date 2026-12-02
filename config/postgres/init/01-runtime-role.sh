#!/bin/sh
# Create a non-superuser runtime role for the bundled PostgreSQL profile.
#
# The official image's POSTGRES_USER is the cluster bootstrap superuser used only
# by the database container itself. The API, migrations and one-shot operator
# commands connect as `melodee_app`, which owns the application database and can
# therefore create the trusted `pg_trgm` extension and its own schema objects
# without a superuser credential. This script runs once, only when the data
# directory is initialised.
set -eu

: "${MELODEE_APP_DB_PASSWORD:?runtime database password is required}"
: "${POSTGRES_DB:?database name is required}"

# The generated password is validated as lowercase hex by scripts/system.py, but
# escape single quotes anyway so a manually supplied value cannot break the SQL.
escaped=$(printf '%s' "$MELODEE_APP_DB_PASSWORD" | sed "s/'/''/g")

psql -v ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" <<SQL
DO \$\$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'melodee_app') THEN
    CREATE ROLE melodee_app LOGIN PASSWORD '$escaped';
  END IF;
END
\$\$;
ALTER DATABASE "$POSTGRES_DB" OWNER TO melodee_app;
GRANT CONNECT ON DATABASE "$POSTGRES_DB" TO melodee_app;
SQL

echo "melodee_app runtime role provisioned; bootstrap superuser is not used by the API"
