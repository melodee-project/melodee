#!/usr/bin/env bash
# Reproducible local release-candidate build. Does not tag, publish, push or
# deploy. Run from the repository root after reviewing the version metadata.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

VERSION="$(tr -d '\n' < VERSION)"
CONTRACT="$(
  node -e 'process.stdout.write(require("./release-metadata.json").supportedApiContract)'
)"
STATUS="$(node -e 'process.stdout.write(require("./release-metadata.json").releaseStatus)')"
if [ -n "${SOURCE_REVISION:-}" ]; then
  REVISION="$SOURCE_REVISION"
else
  REVISION="$(git rev-parse HEAD 2>/dev/null || printf 'unknown')"
  if [ -n "$(git status --porcelain 2>/dev/null)" ]; then
    REVISION="${REVISION}-dirty"
  fi
fi
IMAGE="${MELODEE_RELEASE_IMAGE:-melodee-auth-ui:$VERSION}"

if [ "$STATUS" != "release-candidate" ]; then
  printf 'release: refusing to build status %s without owner authorization\n' "$STATUS" >&2
  exit 2
fi

printf 'release: running the ordinary gate\n'
npm run gate

printf 'release: building %s (revision %s, API %s)\n' "$IMAGE" "$REVISION" "$CONTRACT"
docker build \
  --build-arg "APP_VERSION=$VERSION" \
  --build-arg "SOURCE_REVISION=$REVISION" \
  --build-arg "API_CONTRACT=$CONTRACT" \
  --build-arg "VITE_GOOGLE_CLIENT_ID=${VITE_GOOGLE_CLIENT_ID:-}" \
  --tag "$IMAGE" \
  "$ROOT"

printf 'release: verifying OCI labels and emitted version metadata\n'
# shellcheck disable=SC2016  # the node script below is single-quoted on purpose;
# the expected values reach it through the exported EXPECTED_* environment
docker inspect "$IMAGE" --format '{{json .Config.Labels}}' | EXPECTED_VERSION="$VERSION" EXPECTED_CONTRACT="$CONTRACT" node -e '
  let data = "";
  process.stdin.on("data", (chunk) => (data += chunk));
  process.stdin.on("end", () => {
    const labels = JSON.parse(data);
    const required = {
      "org.opencontainers.image.version": process.env.EXPECTED_VERSION,
      "io.melodee.api-contract": process.env.EXPECTED_CONTRACT,
      "io.melodee.release-status": "release-candidate",
    };
    for (const [key, value] of Object.entries(required)) {
      if (labels[key] !== value) {
        console.error(`release: label ${key}=${labels[key]} != ${value}`);
        process.exit(1);
      }
    }
  });
'
docker run --rm --entrypoint sh "$IMAGE" -c 'cat /usr/share/nginx/html/version.json'

printf 'release: built %s locally; not tagged, pushed or deployed\n' "$IMAGE"
