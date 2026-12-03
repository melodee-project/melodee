#!/usr/bin/env bash
# Deterministic Linux release packaging. Never publishes, signs or tags.
#
# Usage:
#   scripts/package-release.sh [--target TRIPLE] [--check]
#
# Supported targets: x86_64-unknown-linux-gnu, aarch64-unknown-linux-gnu.
# Cross-compilation requires the target toolchain/linker; this script does not
# pretend a cross-built binary has been executed. Runtime qualification must
# happen on the target architecture.
set -euo pipefail
cd "$(dirname "$0")/.."

target=""
check=0
while [ $# -gt 0 ]; do
  case "$1" in
    --target)
      target="${2:?--target requires a triple}"
      shift 2
      ;;
    --check)
      check=1
      shift
      ;;
    *)
      printf 'unknown argument: %s\n' "$1" >&2
      exit 2
      ;;
  esac
done

version=$(tr -d '[:space:]' < VERSION)
epoch="${SOURCE_DATE_EPOCH:-0}"
host_triple=$(rustc -vV | sed -n 's/^host: //p')
triple="${target:-$host_triple}"
case "$triple" in
  x86_64-unknown-linux-gnu) platform="linux-x86_64" ;;
  aarch64-unknown-linux-gnu) platform="linux-aarch64" ;;
  *)
    printf 'unsupported release target %s (Linux x86_64/aarch64 only)\n' "$triple" >&2
    exit 2
    ;;
esac

mkdir -p dist
stage_root="${PWD}/dist/stage-${platform}"
archive="dist/melodee-cli-${version}-${platform}.tar.gz"
source_archive="dist/melodee-cli-${version}-source.tar.gz"

if [ "$check" -eq 1 ]; then
  [ -f "$archive" ] || { printf 'missing %s; run without --check first\n' "$archive" >&2; exit 1; }
  [ -f "${archive}.sha256" ] || { printf 'missing %s.sha256\n' "$archive" >&2; exit 1; }
  (cd dist && sha256sum -c "$(basename "${archive}").sha256")
  listing=$(mktemp)
  trap 'rm -f "$listing"' EXIT
  tar -tzf "$archive" > "$listing"
  grep -q '^melodee-cli-.*/bin/melodee$' "$listing" || {
    printf 'archive does not contain bin/melodee\n' >&2; exit 1;
  }
  grep -q 'completions/melodee.bash' "$listing" || {
    printf 'archive does not contain shell completions\n' >&2; exit 1;
  }
  printf '%s\n' "$archive"
  printf 'archive and checksum verified (contents only; execute on the target architecture)\n'
  exit 0
fi

export SOURCE_DATE_EPOCH="$epoch"
export CARGO_INCREMENTAL=0
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=${PWD}=/build/melodee-cli"
if [ -n "$target" ]; then
  cargo build --locked --release --bin melodee --target "$target"
  binary="target/${target}/release/melodee"
else
  cargo build --locked --release --bin melodee
  binary="target/release/melodee"
fi

rm -rf "$stage_root"
stage="${stage_root}/melodee-cli-${version}"
mkdir -p "$stage/bin" "$stage/completions" "$stage/docs" "$stage/release"
install -m 0755 "$binary" "$stage/bin/melodee"
install -m 0644 README.md LICENSE CHANGELOG.md VERSION "$stage/"
install -m 0644 release/metadata.json "$stage/release/metadata.json"
for doc in docs/*.md; do
  install -m 0644 "$doc" "$stage/docs/"
done
for shell in bash zsh fish elvish powershell; do
  "$stage/bin/melodee" completion "$shell" > "$stage/completions/melodee.${shell}"
done
(
  cd "$stage"
  # shellcheck disable=SC2094  # the digest file is excluded from its own input by
  # the -name guard, and sort buffers every entry before xargs writes it
  find . -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 sha256sum > SHA256SUMS
)
tar --sort=name --mtime="@${epoch}" --owner=0 --group=0 --numeric-owner \
  -C "$stage_root" -cf - "melodee-cli-${version}" | gzip -n -9 > "$archive"
(cd dist && sha256sum "$(basename "$archive")" > "$(basename "$archive").sha256")

# Rebuild the deterministic source archive from the same checkout.
SOURCE_DATE_EPOCH="$epoch" ./scripts/package-source.sh >/dev/null

(
  cd dist
  sha256sum "$(basename "$archive")" "$(basename "$source_archive")" > SHA256SUMS
)
printf '%s\n' "$archive" "${archive}.sha256" "$source_archive" dist/SHA256SUMS
