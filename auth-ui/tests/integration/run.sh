#!/usr/bin/env bash
# Real disposable integration gate for the Auth UI against API 1.0.1.
#
# Builds the API from this repository's api/ directory (contract digest verified), provisions a disposable
# PostgreSQL install through the API's own operator bootstrap command, adds two
# marked test accounts with the API's controlled-test helper, starts Mailpit, a
# controlled OpenID Connect fixture, and the built Auth UI behind an HTTPS nginx
# front door, then runs the Playwright suites.
#
# Requires: docker, psql, openssl, certutil (nss-tools), cargo, node, npm, curl,
# git. Linux. No live provider credentials, SMTP account or production data.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
ORIGINAL_HOME="$HOME"
STATE="$ROOT/tests/integration/.state"
UPSTREAM="$ROOT/tests/integration/upstream.json"

PG_NAME="melodee-auth-ui-it-pg"
MAIL_NAME="melodee-auth-ui-it-mail"
NGINX_NAME="melodee-auth-ui-it-nginx"
IMAGE="melodee-auth-ui:integration"

PG_PORT="${MELODEE_IT_PG_PORT:-55433}"
SMTP_PORT="${MELODEE_IT_SMTP_PORT:-1125}"
MAILPIT_PORT="${MELODEE_IT_MAILPIT_PORT:-8125}"
API_PORT="${MELODEE_IT_API_PORT:-18083}"
UI_PORT="${MELODEE_IT_UI_PORT:-8443}"
GOOGLE_HTTP_PORT="${MELODEE_IT_GOOGLE_HTTP_PORT:-18084}"
GOOGLE_HTTPS_PORT="${MELODEE_IT_GOOGLE_HTTPS_PORT:-19443}"

TEST_ACCOUNT_ID="11111111-1111-4111-8111-111111111111"
TEST_EMAIL="listener@example.test"
TEST_SECOND_ACCOUNT_ID="22222222-2222-4222-8222-222222222222"
TEST_SECOND_EMAIL="second@example.test"
BOOTSTRAP_EMAIL="admin@example.test"
GOOGLE_CLIENT_ID="fixture-client.apps.googleusercontent.com"
GOOGLE_CLIENT_SECRET="fixture-client-secret"
GOOGLE_ISSUER="https://google-fixture.test"
VOLUME_PATH="$STATE/volume"
DB_NAME="melodee_test_root"
DB_URL="postgres://melodee@127.0.0.1:${PG_PORT}/${DB_NAME}"
APP_PASSWORD="$(python3 -c 'import secrets; print(secrets.token_hex(32))')"
APP_URL="postgres://melodee_app:${APP_PASSWORD}@127.0.0.1:${PG_PORT}/${DB_NAME}"

for command in docker psql openssl certutil cargo node npm curl git; do
  command -v "$command" >/dev/null 2>&1 || {
    printf 'integration: missing required command %s\n' "$command" >&2
    exit 2
  }
done

case "$STATE" in
  "$ROOT"/tests/integration/.state) ;;
  *) printf 'integration: refusing unexpected state path %s\n' "$STATE" >&2; exit 2 ;;
esac
REUSE_STATE="${MELODEE_REUSE_STATE:-0}"
if [ "$REUSE_STATE" = "1" ] && [ -x "$STATE/target/api/release/melodee-api" ]; then
  printf 'integration: reusing retained API build and exported source\n'
  rm -rf "${STATE:?}/evidence" "${STATE:?}/report" "${STATE:?}/home"
else
  rm -rf "$STATE"
fi
mkdir -p "$STATE"/{logs,src,tls,report,evidence,target,home,docker}
mkdir -p "$STATE/src/api"
export DOCKER_CONFIG="$STATE/docker"
chmod 700 "$STATE"

API_PID=""
GOOGLE_PID=""
cleanup() {
  local status=$?
  trap - EXIT INT TERM
  set +e
  if [ -n "$API_PID" ]; then kill "$API_PID" >/dev/null 2>&1; wait "$API_PID" 2>/dev/null; fi
  if [ -n "$GOOGLE_PID" ]; then kill "$GOOGLE_PID" >/dev/null 2>&1; wait "$GOOGLE_PID" 2>/dev/null; fi
  if [ "${MELODEE_KEEP_PG:-0}" != "1" ]; then
    docker rm -f "$NGINX_NAME" "$MAIL_NAME" "$PG_NAME" >/dev/null 2>&1
  fi
  HOME="$STATE/home" bash "$ROOT/tests/integration/tls.sh" untrust >/dev/null 2>&1
  if [ "$status" -eq 0 ] && [ "${MELODEE_KEEP_STATE:-0}" != "1" ]; then
    rm -rf "$STATE"
  else
    printf 'integration: state retained at %s\n' "$STATE" >&2
  fi
  exit "$status"
}
trap cleanup EXIT INT TERM

printf 'integration: verifying repository-local API source\n'
API_SRC="${MELODEE_API_SRC:-$ROOT/../api}"
CLI_SRC="${MELODEE_CLI_SRC:-$ROOT/../cli}"
SHARED_SRC="${MELODEE_SHARED_SRC:-$API_SRC/../shared}"
[ -f "$API_SRC/Cargo.toml" ] && [ -f "$API_SRC/openapi/v1/openapi.json" ] || {
  printf 'integration: API source missing at %s\n' "$API_SRC" >&2
  exit 2
}
[ -d "$SHARED_SRC/melodee-metadata" ] || {
  printf 'integration: shared metadata source missing at %s\n' "$SHARED_SRC" >&2
  exit 2
}
API_COMMIT="$(git -C "$API_SRC" rev-parse HEAD 2>/dev/null || printf 'unversioned')"
CLI_COMMIT="$(git -C "$CLI_SRC" rev-parse HEAD 2>/dev/null || printf 'unversioned')"
EXPECTED_DIGEST="$(node -e "process.stdout.write(require('$UPSTREAM').api.artifactSha256)")"
ACTUAL_DIGEST="$(sha256sum "$API_SRC/openapi/v1/openapi.json" | cut -d' ' -f1)"
[ "$ACTUAL_DIGEST" = "$EXPECTED_DIGEST" ] || {
  printf 'integration: API contract digest %s != reviewed %s\n' "$ACTUAL_DIGEST" "$EXPECTED_DIGEST" >&2
  exit 2
}
if [ "$REUSE_STATE" != "1" ] || [ ! -x "$STATE/target/api/release/melodee-api" ]; then
  rm -rf "$STATE/src/api" "$STATE/src/shared"
  mkdir -p "$STATE/src/api" "$STATE/src/shared"
  (cd "$API_SRC" && tar --exclude=./target --exclude=./.git -cf - .) | tar -xf - -C "$STATE/src/api" || exit 1
  (cd "$SHARED_SRC" && tar --exclude=target --exclude=.git -cf - .) | tar -xf - -C "$STATE/src/shared" || exit 1
  printf 'integration: building pinned API\n'
  (
    cd "$STATE/src/api"
    CARGO_TARGET_DIR="$STATE/target/api" cargo build --release --locked
  ) >"$STATE/logs/build-api.log" 2>&1 || { tail -60 "$STATE/logs/build-api.log" >&2; exit 1; }
else
  if [ ! -d "$STATE/src/shared/melodee-metadata" ]; then
    rm -rf "$STATE/src/shared"
    mkdir -p "$STATE/src/shared"
    (cd "$SHARED_SRC" && tar --exclude=target --exclude=.git -cf - .) | tar -xf - -C "$STATE/src/shared" || exit 1
  fi
  printf 'integration: retained pinned API binary\n'
fi
API_BIN="$STATE/target/api/release/melodee-api"
[ -x "$API_BIN" ] || { printf 'integration: API binary missing\n' >&2; exit 1; }

printf 'integration: starting disposable PostgreSQL and Mailpit\n'
docker rm -f "$PG_NAME" "$MAIL_NAME" "$NGINX_NAME" >/dev/null 2>&1 || true
docker run -d --name "$PG_NAME" \
  -e POSTGRES_USER=melodee \
  -e POSTGRES_HOST_AUTH_METHOD=trust \
  -e POSTGRES_DB="$DB_NAME" \
  -p "${PG_PORT}:5432" postgres:17.6-bookworm@sha256:f3bd19c606e442c3d7bdfa8002e03fe260a1023351e0ea4598032022b68dd6e3 >/dev/null
for _ in $(seq 1 60); do
  pg_isready -h 127.0.0.1 -p "$PG_PORT" -U melodee >/dev/null 2>&1 && break
  sleep 1
done
pg_isready -h 127.0.0.1 -p "$PG_PORT" -U melodee >/dev/null

docker run -d --name "$MAIL_NAME" \
  -p "${SMTP_PORT}:1025" -p "${MAILPIT_PORT}:8025" \
  axllent/mailpit:latest >/dev/null
for _ in $(seq 1 30); do
  curl -fsS "http://127.0.0.1:${MAILPIT_PORT}/api/v1/messages" >/dev/null 2>&1 && break
  sleep 1
done

printf 'integration: generating and trusting disposable TLS\n'
bash "$ROOT/tests/integration/tls.sh" generate "$STATE/tls" >/dev/null
# The disposable test edge runs as its image user; this key is not a real secret.
chmod 644 "$STATE/tls/server.key"
HOME="$STATE/home" bash "$ROOT/tests/integration/tls.sh" trust "$STATE/tls/ca.crt"

printf 'integration: applying the schema with the operator credential and provisioning the restricted role\n'
env MELODEE_DATABASE_URL="$DB_URL" "$API_BIN" migrate >"$STATE/logs/migrate.log" 2>&1
psql "$DB_URL" -q -v ON_ERROR_STOP=1 -v app_password="$APP_PASSWORD" <<'SQL'
CREATE ROLE melodee_app LOGIN PASSWORD :'app_password'
  NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
GRANT CONNECT, TEMPORARY ON DATABASE melodee_test_root TO melodee_app;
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
printf 'integration: provisioning the installation through the operator bootstrap command\n'
BOOTSTRAP_OUT="$STATE/bootstrap.out"
(
  cd "$STATE/src/api"
  env \
    MELODEE_DATABASE_URL="$DB_URL" \
    MELODEE_PUBLIC_BASE_URL="https://localhost:${UI_PORT}" \
    "$API_BIN" bootstrap --name "Integration Administrator"
) >"$BOOTSTRAP_OUT" 2>"$STATE/logs/bootstrap.err" || {
  tail -40 "$STATE/logs/bootstrap.err" >&2
  exit 1
}
chmod 600 "$BOOTSTRAP_OUT"
BOOTSTRAP_CHALLENGE="$(node -e '
  const fs = require("fs");
  const text = fs.readFileSync(process.argv[1], "utf8");
  const match = /\{"code":"([0-9a-f]{64})"\}/.exec(text);
  if (!match) process.exit(1);
  process.stdout.write(match[1]);
' "$BOOTSTRAP_OUT")" || { printf 'integration: bootstrap challenge not found\n' >&2; exit 1; }
BOOTSTRAP_ACCOUNT_ID="$(node -e '
  const fs = require("fs");
  const text = fs.readFileSync(process.argv[1], "utf8");
  const match = /Administrator account: ([0-9a-f-]{36})/.exec(text);
  if (!match) process.exit(1);
  process.stdout.write(match[1]);
' "$BOOTSTRAP_OUT")" || { printf 'integration: bootstrap account not found\n' >&2; exit 1; }
printf 'integration: bootstrap pending for administrator account %s\n' "$BOOTSTRAP_ACCOUNT_ID"

printf 'integration: seeding marked disposable test accounts and writable volume\n'
mkdir -p "$STATE/src/api/examples"
cp "$ROOT/tests/integration/seed_fixture.rs" "$STATE/src/api/examples/seed_fixture.rs"
(
  cd "$STATE/src/api"
  CARGO_TARGET_DIR="$STATE/target/api" \
  MELODEE_DATABASE_URL="$DB_URL" \
  SEED_ACCOUNT_ID="$TEST_ACCOUNT_ID" \
  SEED_EMAIL="$TEST_EMAIL" \
  SEED_SECOND_ACCOUNT_ID="$TEST_SECOND_ACCOUNT_ID" \
  SEED_SECOND_EMAIL="$TEST_SECOND_EMAIL" \
  SEED_VOLUME_PATH="$VOLUME_PATH" \
  cargo run --release --locked --example seed_fixture
) >"$STATE/logs/seed.log" 2>&1 || { tail -60 "$STATE/logs/seed.log" >&2; exit 1; }

printf 'integration: building Auth UI OCI image\n'
docker build \
  --build-arg "VITE_GOOGLE_CLIENT_ID=$GOOGLE_CLIENT_ID" \
  --tag "$IMAGE" "$ROOT" >"$STATE/logs/build-image.log" 2>&1 || {
  tail -60 "$STATE/logs/build-image.log" >&2
  exit 1
}

printf 'integration: starting controlled OpenID Connect fixture\n'
env \
  GOOGLE_FIXTURE_HTTP_PORT="$GOOGLE_HTTP_PORT" \
  GOOGLE_FIXTURE_HTTPS_PORT="$GOOGLE_HTTPS_PORT" \
  GOOGLE_FIXTURE_CLIENT_ID="$GOOGLE_CLIENT_ID" \
  GOOGLE_FIXTURE_CLIENT_SECRET="$GOOGLE_CLIENT_SECRET" \
  GOOGLE_FIXTURE_ISSUER="$GOOGLE_ISSUER" \
  GOOGLE_FIXTURE_TLS_CERT="$STATE/tls/server.crt" \
  GOOGLE_FIXTURE_TLS_KEY="$STATE/tls/server.key" \
  node "$ROOT/tests/integration/google-fixture.mjs" >"$STATE/logs/google.log" 2>&1 &
GOOGLE_PID=$!
for _ in $(seq 1 30); do
  curl -fsS "http://127.0.0.1:${GOOGLE_HTTP_PORT}/health" >/dev/null 2>&1 && break
  sleep 1
done
curl -fsS "http://127.0.0.1:${GOOGLE_HTTP_PORT}/health" >/dev/null || {
  tail -40 "$STATE/logs/google.log" >&2
  exit 1
}

printf 'integration: starting real API with Google and WebAuthn fixtures\n'
env \
  MELODEE_DATABASE_URL="$APP_URL" \
  MELODEE_HTTP_BIND="127.0.0.1:${API_PORT}" \
  MELODEE_PUBLIC_BASE_URL="https://localhost:${UI_PORT}" \
  MELODEE_SMTP_HOST=127.0.0.1 \
  MELODEE_SMTP_PORT="$SMTP_PORT" \
  MELODEE_SMTP_TLS=none \
  MELODEE_SMTP_FROM="melodee@example.test" \
  MELODEE_WEBAUTHN_RP_ID=localhost \
  MELODEE_WEBAUTHN_RP_NAME="Melodee Integration" \
  MELODEE_WEBAUTHN_ORIGIN="https://localhost:${UI_PORT}" \
  MELODEE_GOOGLE_CLIENT_ID="$GOOGLE_CLIENT_ID" \
  MELODEE_GOOGLE_CLIENT_SECRET="$GOOGLE_CLIENT_SECRET" \
  MELODEE_GOOGLE_ISSUER="$GOOGLE_ISSUER" \
  MELODEE_GOOGLE_JWKS_URL="http://127.0.0.1:${GOOGLE_HTTP_PORT}/jwks" \
  MELODEE_GOOGLE_REDIRECT_URI="https://localhost:${UI_PORT}/api/v1/auth/google/sign-in/callback" \
  MELODEE_GOOGLE_AUTH_URL="https://localhost:${GOOGLE_HTTPS_PORT}/authorize" \
  MELODEE_GOOGLE_TOKEN_URL="http://127.0.0.1:${GOOGLE_HTTP_PORT}/token" \
  MELODEE_AUTH_BROWSER_RETURN_URL="https://localhost:${UI_PORT}/auth/account?google=signedin" \
  MELODEE_LOG_FILTER=info \
  MELODEE_LOG_FORMAT=text \
  "$API_BIN" >"$STATE/logs/api.log" 2>&1 &
API_PID=$!
for _ in $(seq 1 60); do
  curl -fsS "http://127.0.0.1:${API_PORT}/healthz" >/dev/null 2>&1 && break
  sleep 1
done
curl -fsS "http://127.0.0.1:${API_PORT}/healthz" >/dev/null || {
  tail -60 "$STATE/logs/api.log" >&2
  exit 1
}

printf 'integration: starting HTTPS front door\n'
chmod 777 "$STATE/logs"
docker run -d --name "$NGINX_NAME" --network host \
  -e MELODEE_API_UPSTREAM="127.0.0.1:${API_PORT}" \
  -e MELODEE_UI_PORT="$UI_PORT" \
  -v "$STATE/tls/server.crt:/etc/nginx/tls/server.crt:ro" \
  -v "$STATE/tls/server.key:/etc/nginx/tls/server.key:ro" \
  -v "$STATE/logs:/var/log/nginx" \
  "$IMAGE" >/dev/null
for _ in $(seq 1 30); do
  curl -fsS --cacert "$STATE/tls/ca.crt" "https://localhost:${UI_PORT}/auth/login" >/dev/null 2>&1 && break
  sleep 1
done
curl -fsS --cacert "$STATE/tls/ca.crt" "https://localhost:${UI_PORT}/auth/login" >/dev/null || {
  docker logs "$NGINX_NAME" >&2 || true
  exit 1
}

printf 'integration: running Playwright qualification suites\n'
set +e
(
  cd "$ROOT"
  env \
    AUTH_UI_BASE_URL="https://localhost:${UI_PORT}" \
    MELODEE_API_BASE_URL="http://127.0.0.1:${API_PORT}" \
    MAILPIT_URL="http://127.0.0.1:${MAILPIT_PORT}" \
    MELODEE_DATABASE_URL="$DB_URL" \
    TEST_EMAIL="$TEST_EMAIL" \
    TEST_ACCOUNT_ID="$TEST_ACCOUNT_ID" \
    TEST_SECOND_EMAIL="$TEST_SECOND_EMAIL" \
    TEST_SECOND_ACCOUNT_ID="$TEST_SECOND_ACCOUNT_ID" \
    BOOTSTRAP_EMAIL="$BOOTSTRAP_EMAIL" \
    BOOTSTRAP_ACCOUNT_ID="$BOOTSTRAP_ACCOUNT_ID" \
    BOOTSTRAP_CHALLENGE="$BOOTSTRAP_CHALLENGE" \
    GOOGLE_FIXTURE_HTTP="http://127.0.0.1:${GOOGLE_HTTP_PORT}" \
    GOOGLE_CLIENT_ID="$GOOGLE_CLIENT_ID" \
    GOOGLE_FIXTURE_ISSUER="$GOOGLE_ISSUER" \
    MELODEE_DEVICE_CLIENT="$ROOT/tests/integration/device-client.mjs" \
    EVIDENCE_DIR="$STATE/evidence" \
    NGINX_LOG="$STATE/logs/access.log" \
    API_LOG="$STATE/logs/api.log" \
    PLAYWRIGHT_JSON_OUTPUT="$STATE/report/playwright.json" \
    API_CONTRACT_VERSION="$(node -e "process.stdout.write(require('$UPSTREAM').api.contractVersion)")" \
    UPSTREAM_API_COMMIT="$API_COMMIT" \
    UPSTREAM_CLI_COMMIT="$CLI_COMMIT" \
    PLAYWRIGHT_VERSION="$(npx playwright --version)" \
    NODE_EXTRA_CA_CERTS="$STATE/tls/ca.crt" \
    HOME="$STATE/home" \
    PLAYWRIGHT_BROWSERS_PATH="${ORIGINAL_HOME}/.cache/ms-playwright" \
    npx playwright test --config playwright.config.ts ${MELODEE_PLAYWRIGHT_TARGET:+"$MELODEE_PLAYWRIGHT_TARGET"}
)
PLAYWRIGHT_STATUS=$?
set -e
if [ "$PLAYWRIGHT_STATUS" -ne 0 ]; then
  printf 'integration: FAIL (Playwright exit %s)\n' "$PLAYWRIGHT_STATUS" >&2
  exit "$PLAYWRIGHT_STATUS"
fi

printf 'integration: publishing evidence\n'
mkdir -p "$ROOT/design/evidence"
if compgen -G "$STATE/evidence/*.json" >/dev/null; then
  cp "$STATE"/evidence/*.json "$ROOT/design/evidence/"
fi
printf 'integration: PASS\n'
