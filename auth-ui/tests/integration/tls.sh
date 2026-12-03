#!/usr/bin/env bash
# Disposable local TLS for the integration front door.
#
# Generates a test CA and a leaf certificate for localhost, and optionally
# installs the CA in the current user's NSS database so Playwright's Chromium
# trusts it through normal certificate validation. No invalid-certificate bypass
# is used. `untrust` removes the CA again.
set -euo pipefail

NICKNAME="melodee-auth-ui-integration-ca"
NSSDB="${MELODEE_NSSDB:-${HOME}/.pki/nssdb}"

usage() {
  printf 'usage: %s generate <outdir> | trust <ca.crt> | untrust\n' "$0" >&2
  exit 2
}

generate() {
  local out="${1:?output directory required}"
  mkdir -p "$out"
  openssl req -x509 -newkey rsa:2048 -sha256 -days 2 -nodes \
    -keyout "$out/ca.key" -out "$out/ca.crt" \
    -subj "/CN=Melodee Auth UI Integration CA" \
    -addext "basicConstraints=critical,CA:TRUE" \
    -addext "keyUsage=critical,keyCertSign,cRLSign" >/dev/null 2>&1
  openssl req -newkey rsa:2048 -sha256 -nodes \
    -keyout "$out/server.key" -out "$out/server.csr" \
    -subj "/CN=localhost" \
    -addext "subjectAltName=DNS:localhost,IP:127.0.0.1" >/dev/null 2>&1
  cat >"$out/server.ext" <<'EOF'
subjectAltName=DNS:localhost,IP:127.0.0.1
basicConstraints=CA:FALSE
keyUsage=critical,digitalSignature,keyEncipherment
extendedKeyUsage=serverAuth
EOF
  openssl x509 -req -sha256 -days 2 \
    -in "$out/server.csr" -CA "$out/ca.crt" -CAkey "$out/ca.key" \
    -CAcreateserial -out "$out/server.crt" -extfile "$out/server.ext" >/dev/null 2>&1
  # ca.key never leaves this host. server.key is mounted read-only into the
  # non-root (USER nginx) static container, which must be able to read it; a
  # 48-hour disposable leaf key is world-readable by design here.
  chmod 600 "$out/ca.key"
  chmod 644 "$out/server.key"
  openssl verify -CAfile "$out/ca.crt" "$out/server.crt" >/dev/null
}

trust() {
  local ca="${1:?CA certificate required}"
  command -v certutil >/dev/null 2>&1 || {
    printf 'tls: certutil (nss-tools) is required to trust the test CA\n' >&2
    exit 2
  }
  if [ ! -f "$NSSDB/cert9.db" ]; then
    mkdir -p "$NSSDB"
    chmod 700 "$NSSDB"
    certutil -N --empty-password -d "sql:${NSSDB}" >/dev/null
  fi
  certutil -D -n "$NICKNAME" -d "sql:${NSSDB}" >/dev/null 2>&1 || true
  certutil -A -n "$NICKNAME" -t "C,," -i "$ca" -d "sql:${NSSDB}" >/dev/null
  printf 'tls: trusted disposable test CA in %s (nickname %s)\n' "$NSSDB" "$NICKNAME"
}

untrust() {
  if command -v certutil >/dev/null 2>&1 && [ -f "$NSSDB/cert9.db" ]; then
    certutil -D -n "$NICKNAME" -d "sql:${NSSDB}" >/dev/null 2>&1 || true
  fi
}

case "${1:-}" in
  generate) generate "${2:-}" ;;
  trust) trust "${2:-}" ;;
  untrust) untrust ;;
  *) usage ;;
esac
