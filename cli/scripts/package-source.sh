#!/usr/bin/env bash
# Deterministic source archive for review/handoff. Does not publish or sign.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$(cd .. && pwd)
version=$(tr -d '[:space:]' < VERSION)
epoch=${SOURCE_DATE_EPOCH:-0}
mkdir -p dist
archive="dist/melodee-cli-${version}-source.tar.gz"
# The archive is a small monorepo subset: the component and the shared crate
# remain siblings so the reviewed relative path dependency needs no generated
# manifest or duplicated source copy.
tar --sort=name --mtime="@${epoch}" --owner=0 --group=0 --numeric-owner \
  --exclude='cli/target' --exclude='cli/dist' --exclude='cli/.local' \
  --exclude='shared/melodee-metadata/target' \
  --exclude='__pycache__' --exclude='*.pyc' \
  --transform "s,^,melodee-cli-${version}/," \
  -C "${root}" -cf - cli shared/melodee-metadata | gzip -n -9 > "${archive}"
sha256sum "${archive}" > "${archive}.sha256"
printf '%s\n' "${archive}" "${archive}.sha256"
