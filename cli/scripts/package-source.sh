#!/usr/bin/env bash
# Deterministic source archive for review/handoff. Does not publish or sign.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(tr -d '[:space:]' < VERSION)
epoch=${SOURCE_DATE_EPOCH:-0}
mkdir -p dist
archive="dist/melodee-cli-${version}-source.tar.gz"
tar --sort=name --mtime="@${epoch}" --owner=0 --group=0 --numeric-owner \
  --exclude='./.git' --exclude='./target' --exclude='./dist' \
  --exclude='./.local' --exclude='__pycache__' --exclude='*.pyc' \
  --transform "s,^\.,melodee-cli-${version}," \
  -cf - . | gzip -n -9 > "${archive}"
sha256sum "${archive}" > "${archive}.sha256"
printf '%s\n' "${archive}" "${archive}.sha256"
