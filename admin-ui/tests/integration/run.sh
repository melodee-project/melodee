#!/usr/bin/env bash
# Disposable real-stack integration for melodee-admin-ui.
#
# Creates a throwaway PostgreSQL cluster, temporary Storage Volumes, a pinned
# melodee-api build, a bootstrap administrator session and a Vite dev server that
# proxies to that API. No production media, NAS, database or credentials are used.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
api_bin="${MELODEE_API_BIN:-/tmp/melodee-api-pinned-target/debug/melodee-api}"
[ -x "$api_bin" ] || { echo "integration: pinned API binary missing at $api_bin" >&2; exit 2; }

workdir="$(mktemp -d "${TMPDIR:-/tmp}/melodee-admin-integration.XXXXXX")"
pgdata="$workdir/pg"
socket="$workdir/socket"
vol_a="$workdir/volume-a"
vol_b="$workdir/volume-b"
pg_port="${MELODEE_INTEGRATION_PG_PORT:-55434}"
api_port="${MELODEE_INTEGRATION_API_PORT:-18080}"
ui_port="${MELODEE_INTEGRATION_UI_PORT:-5174}"
api_pid=""
ui_pid=""

# shellcheck disable=SC2329  # invoked indirectly by the trap below
cleanup() {
  if [ -n "$ui_pid" ]; then
    kill -- -"$ui_pid" 2>/dev/null || kill "$ui_pid" 2>/dev/null || true
  fi
  [ -n "$api_pid" ] && kill "$api_pid" 2>/dev/null || true
  if [ -f "$pgdata/postmaster.pid" ]; then
    pg_ctl -D "$pgdata" -m immediate stop >/dev/null 2>&1 || true
  fi
  if [ "${MELODEE_KEEP_INTEGRATION:-0}" != "1" ]; then
    rm -rf "$workdir"
  else
    echo "integration: retained $workdir"
  fi
}
trap cleanup EXIT INT TERM

mkdir -p "$socket" "$vol_a/objects/integration" "$vol_a/.staging" "$vol_b/objects" "$vol_b/.staging" "$workdir/state"
initdb -D "$pgdata" -A trust -U melodee --no-sync >/dev/null
pg_ctl -D "$pgdata" -w -l "$workdir/postgres.log" \
  -o "-k $socket -p $pg_port -c listen_addresses='' -c fsync=off" start >/dev/null
createdb -h "$socket" -p "$pg_port" -U melodee melodee_test_admin_ui
url="postgres://melodee@127.0.0.1:${pg_port}/melodee_test_admin_ui?host=${socket}"
# The disposable cluster is created by the bootstrap administrator. The API under
# test connects with an independent restricted role, matching the composed model.
app_password="$(python3 -c 'import secrets; print(secrets.token_hex(32))')"
app_url="postgres://melodee_app:${app_password}@127.0.0.1:${pg_port}/melodee_test_admin_ui?host=${socket}"

export MELODEE_DATABASE_URL="$url"
export MELODEE_APP_DB_PASSWORD="$app_password"
export MELODEE_HTTP_BIND="127.0.0.1:${api_port}"
export MELODEE_PUBLIC_BASE_URL="http://localhost:${ui_port}"
export MELODEE_LOG_FILTER="${MELODEE_LOG_FILTER:-warn}"
export MELODEE_LOG_FORMAT=text

"$api_bin" migrate >"$workdir/migrate.log" 2>&1
psql "$url" -q -v ON_ERROR_STOP=1 -v app_password="$app_password" <<'SQL'
CREATE ROLE melodee_app LOGIN PASSWORD :'app_password'
  NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
GRANT CONNECT, TEMPORARY ON DATABASE melodee_test_admin_ui TO melodee_app;
GRANT USAGE ON SCHEMA public TO melodee_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO melodee_app;
GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO melodee_app;
GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA public TO melodee_app;
ALTER DEFAULT PRIVILEGES IN SCHEMA public
  GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO melodee_app;
ALTER DEFAULT PRIVILEGES IN SCHEMA public
  GRANT USAGE, SELECT ON SEQUENCES TO melodee_app;
ALTER DEFAULT PRIVILEGES IN SCHEMA public
  GRANT EXECUTE ON FUNCTIONS TO melodee_app;
SQL
bootstrap_output="$("$api_bin" bootstrap --name 'Integration Administrator')"
printf '%s\n' "$bootstrap_output" >"$workdir/bootstrap.log"
code="$(printf '%s\n' "$bootstrap_output" | sed -n 's/.*"code":"\([^"]*\)".*/\1/p' | head -1)"
account_id="$(printf '%s\n' "$bootstrap_output" | sed -n 's/.*Administrator account: *//p' | head -1)"
[ -n "$code" ] && [ -n "$account_id" ] || { echo "integration: bootstrap output not understood" >&2; cat "$workdir/bootstrap.log" >&2; exit 1; }

printf 'volume_id=%s\n' '66666666-6666-4666-8666-666666666666' >"$vol_a/.melodee-volume"
printf 'volume_id=%s\n' '77777777-7777-4777-8777-777777777777' >"$vol_b/.melodee-volume"
asset_file="$vol_a/objects/integration/asset.flac"
printf 'melodee admin integration synthetic object\n' >"$asset_file"
digest="$(sha256sum "$asset_file" | cut -d' ' -f1)"
bytes="$(wc -c <"$asset_file" | tr -d ' ')"
psql "$url" -q -v ON_ERROR_STOP=1 \
  -v vol_a="$vol_a" -v vol_b="$vol_b" -v digest="$digest" -v bytes="$bytes" \
  -f "$root/tests/integration/seed.sql" >"$workdir/seed.log"

if [ "${MELODEE_SCALE:-0}" = "1" ]; then
  scale_tracks="${MELODEE_SCALE_TRACKS:-500000}"
  echo "integration: seeding $scale_tracks scale Tracks (synthetic only)"
  psql "$url" -q -v ON_ERROR_STOP=1 -c \
    "INSERT INTO track (public_id, title, title_key)
     SELECT gen_random_uuid(), 'Scale Track ' || g, 'scale track ' || g
     FROM generate_series(1, $scale_tracks) AS g;"
fi
export INTEGRATION_SCALE="${MELODEE_SCALE:-0}"
export INTEGRATION_SCALE_TRACKS="${MELODEE_SCALE_TRACKS:-500000}"

MELODEE_DATABASE_URL="$app_url" "$api_bin" serve >"$workdir/api.log" 2>&1 &
api_pid=$!
for _ in $(seq 1 60); do
  if curl -fsS "http://127.0.0.1:${api_port}/healthz" >/dev/null 2>&1; then break; fi
  sleep 0.5
done
curl -fsS "http://127.0.0.1:${api_port}/healthz" >/dev/null

curl -sS -D "$workdir/bootstrap.headers" -o "$workdir/bootstrap.body" \
  -X POST "http://127.0.0.1:${api_port}/api/v1/auth/bootstrap" \
  -H "Origin: http://localhost:${ui_port}" \
  -H 'Content-Type: application/json' \
  --data "$(printf '{"code":"%s"}' "$code")"
grep -qi '^set-cookie: melodee_session=' "$workdir/bootstrap.headers" || {
  echo "integration: bootstrap did not issue a browser session cookie" >&2
  cat "$workdir/bootstrap.body" >&2; exit 1
}

python3 - "$workdir/bootstrap.headers" "$workdir/state/storage.json" <<'PY'
import json, sys
headers = open(sys.argv[1], encoding="utf-8").read().splitlines()
cookies = []
for line in headers:
    if not line.lower().startswith("set-cookie:"):
        continue
    raw = line.split(":", 1)[1].strip()
    pair = raw.split(";", 1)[0]
    name, value = pair.split("=", 1)
    cookies.append({
        "name": name,
        "value": value,
        "domain": "localhost",
        "path": "/",
        "httpOnly": name == "melodee_session",
        "secure": False,
        "sameSite": "Lax",
    })
json.dump({"cookies": cookies, "origins": []}, open(sys.argv[2], "w"), indent=2)
PY

setsid bash -c "cd '$root' && exec env VITE_API_PROXY='http://127.0.0.1:${api_port}' npx vite --port '$ui_port' --strictPort" \
  >"$workdir/vite.log" 2>&1 < /dev/null &
ui_pid=$!
for _ in $(seq 1 80); do
  if curl -fsS "http://localhost:${ui_port}/admin/" >/dev/null 2>&1; then break; fi
  sleep 0.5
done
curl -fsS "http://localhost:${ui_port}/admin/" >/dev/null || {
  echo "integration: Vite did not start" >&2; cat "$workdir/vite.log" >&2; exit 1; }

export INTEGRATION_BASE_URL="http://localhost:${ui_port}"
export INTEGRATION_STORAGE_STATE="$workdir/state/storage.json"
export INTEGRATION_API_BASE="http://127.0.0.1:${api_port}"
export INTEGRATION_ACCOUNT_ID="$account_id"
export INTEGRATION_VOLUME_A="66666666-6666-4666-8666-666666666666"
export INTEGRATION_VOLUME_B="77777777-7777-4777-8777-777777777777"
export INTEGRATION_ASSET="88888888-8888-4888-8888-888888888888"
export INTEGRATION_TRACK_A="22222222-2222-4222-8222-222222222222"
export INTEGRATION_TRACK_B="33333333-3333-4333-8333-333333333333"
export INTEGRATION_SECOND_ACCOUNT="99999999-9999-4999-8999-999999999999"

if [ "$#" -gt 0 ]; then
  # An explicit selection owns its own ordering and shares the one bootstrap
  # browser session exactly as before.
  set +e
  ( cd "$root" && npx playwright test -c playwright.integration.config.ts "$@" )
  status=$?
  set -e
else
  # The suite shares one bootstrap browser session. The @destructive
  # session-invalidation check signs out, and the API revokes that session by
  # design, so it runs in a final phase after every session-preserving spec. It
  # only runs when the first phase passed, which keeps that phase's screenshots
  # and traces (a second Playwright invocation resets test-results).
  set +e
  ( cd "$root" && npx playwright test -c playwright.integration.config.ts --grep-invert @destructive )
  status=$?
  if [ "$status" -eq 0 ]; then
    ( cd "$root" && npx playwright test -c playwright.integration.config.ts --grep @destructive )
    status=$?
  fi
  set -e
fi
if [ "$status" -ne 0 ]; then
  echo "— api log tail —" >&2; tail -40 "$workdir/api.log" >&2 || true
  echo "— vite log tail —" >&2; tail -20 "$workdir/vite.log" >&2 || true
fi
exit "$status"
