#!/usr/bin/env bash
# Local OCI/static-web smoke verification. Requires Docker and openssl.
# Does not push, tag for release, deploy or contact production.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
STATE="$ROOT/tests/integration/.state-container"
PORT="${MELODEE_CONTAINER_PORT:-9543}"
IMAGE="${MELODEE_CONTAINER_IMAGE:-melodee-auth-ui:container-check}"
NAME="melodee-auth-ui-container-check"
VERSION="$(tr -d '\n' < "$ROOT/VERSION")"
CONTRACT="$(node -e 'process.stdout.write(require(process.argv[1]).supportedApiContract)' "$ROOT/release-metadata.json")"

case "$STATE" in
  "$ROOT"/tests/integration/.state-container) ;;
  *) printf 'container-check: refusing unexpected state path %s\n' "$STATE" >&2; exit 2 ;;
esac
rm -rf "$STATE"
mkdir -p "$STATE/docker"
export DOCKER_CONFIG="$STATE/docker"
cleanup() {
  local status=$?
  trap - EXIT INT TERM
  set +e
  docker rm -f "$NAME" >/dev/null 2>&1
  rm -rf "$STATE"
  exit "$status"
}
trap cleanup EXIT INT TERM

bash "$ROOT/tests/integration/tls.sh" generate "$STATE/tls" >/dev/null
docker build \
  --build-arg "APP_VERSION=$VERSION" \
  --build-arg "SOURCE_REVISION=container-check" \
  --build-arg "API_CONTRACT=$CONTRACT" \
  --tag "$IMAGE" "$ROOT" >"$STATE/build.log" 2>&1 || {
  tail -40 "$STATE/build.log" >&2
  exit 1
}

docker run -d --name "$NAME" --network host \
  -e MELODEE_API_UPSTREAM="127.0.0.1:1" \
  -e MELODEE_UI_PORT="$PORT" \
  -v "$STATE/tls/server.crt:/etc/nginx/tls/server.crt:ro" \
  -v "$STATE/tls/server.key:/etc/nginx/tls/server.key:ro" \
  "$IMAGE" >/dev/null

READY=no
for _ in $(seq 1 30); do
  if curl -fsS --cacert "$STATE/tls/ca.crt" "https://localhost:${PORT}/auth/login" >/dev/null 2>&1; then
    READY=yes
    break
  fi
  sleep 1
done
if [ "$READY" != yes ]; then
  printf 'container-check: listener on port %s never became ready; container logs:\n' "$PORT" >&2
  docker logs "$NAME" >&2 2>&1 || true
  exit 1
fi

LABELS="$(docker inspect "$IMAGE" --format '{{json .Config.Labels}}')"
# shellcheck disable=SC2016  # quoted node script; values arrive via EXPECTED_* env
EXPECTED_VERSION="$VERSION" EXPECTED_CONTRACT="$CONTRACT" node -e '
  const labels = JSON.parse(process.argv[1]);
  const required = {
    "org.opencontainers.image.version": process.env.EXPECTED_VERSION,
    "io.melodee.api-contract": process.env.EXPECTED_CONTRACT,
    "io.melodee.release-status": "release-candidate",
  };
  for (const [key, value] of Object.entries(required)) {
    if (labels[key] !== value) {
      console.error(`container-check: label ${key}=${labels[key]} != ${value}`);
      process.exit(1);
    }
  }
  console.log(`container-check: labels OK (${Object.keys(labels).length} labels)`);
' "$LABELS" EXPECTED_VERSION="$VERSION" EXPECTED_CONTRACT="$CONTRACT"

HEADERS="$(curl -sS --cacert "$STATE/tls/ca.crt" -D - "https://localhost:${PORT}/auth/login" -o /dev/null)"
for expected in \
  "Cache-Control: no-store" \
  "Content-Security-Policy:" \
  "frame-ancestors 'none'" \
  "X-Content-Type-Options: nosniff" \
  "Referrer-Policy: no-referrer" \
  "X-Frame-Options: DENY"; do
  printf '%s' "$HEADERS" | grep -qi -- "$expected" || {
    printf 'container-check: missing header %s\n' "$expected" >&2
    exit 1
  }
done
printf 'container-check: security headers OK\n'

VERSION_JSON="$(curl -fsS --cacert "$STATE/tls/ca.crt" "https://localhost:${PORT}/version.json")"
# shellcheck disable=SC2016  # quoted node script; values arrive via EXPECTED_* env
printf '%s' "$VERSION_JSON" | EXPECTED_VERSION="$VERSION" EXPECTED_CONTRACT="$CONTRACT" node -e '
  let data = "";
  process.stdin.on("data", (chunk) => (data += chunk));
  process.stdin.on("end", () => {
    const body = JSON.parse(data);
    if (body.version !== process.env.EXPECTED_VERSION) {
      console.error(`container-check: version.json ${body.version} != ${process.env.EXPECTED_VERSION}`);
      process.exit(1);
    }
    if (body.supportedApiContract !== process.env.EXPECTED_CONTRACT) {
      console.error("container-check: version.json contract mismatch");
      process.exit(1);
    }
    console.log(`container-check: version.json OK (${body.version}, ${body.supportedApiContract})`);
  });
' EXPECTED_VERSION="$VERSION" EXPECTED_CONTRACT="$CONTRACT"

IMAGE_VALUE="$IMAGE" VERSION_JSON_VALUE="$VERSION_JSON" VERSION_VALUE="$VERSION" CONTRACT_VALUE="$CONTRACT" node -e '
  const fs = require("fs");
  fs.writeFileSync(
    "design/evidence/A10-CONTAINER-VERIFICATION.json",
    JSON.stringify(
      {
        schema: "melodee-auth-ui-container-verification/1",
        generatedAt: new Date().toISOString(),
        image: process.env.IMAGE_VALUE,
        applicationVersion: process.env.VERSION_VALUE,
        supportedApiContract: process.env.CONTRACT_VALUE,
        labels: "verified",
        httpsHeaders: "verified",
        versionJson: JSON.parse(process.env.VERSION_JSON_VALUE),
        result: "PASS",
        notes:
          "Static OCI image, HTTPS nginx, security headers, OCI labels and /version.json verified. Not a production deployment.",
      },
      null,
      2,
    ) + "\n",
  );
'

printf 'container-check: PASS (static OCI image, HTTPS headers, labels, version metadata)\n'
