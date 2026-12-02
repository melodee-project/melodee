#!/usr/bin/env bash
# Disposable PostgreSQL harness for the database suite (S0-02).
#
#   scripts/dev-db.sh run [cargo args...]   create a throwaway cluster, run the
#                                           database suite, tear the cluster down
#   scripts/dev-db.sh evidence [args...]    measure schema footprint and query
#                                           plans on the same throwaway cluster
#   scripts/dev-db.sh exec <command...>     run any command with the cluster
#                                           configured (e.g. the full gate)
#
# An isolated cluster is created under a temporary directory and listens on a
# unix socket only (no TCP). Nothing connects to an existing server, and there is
# no default that could reach a development or production database.
#
# To use an already running *disposable* server instead, set
# MELODEE_TEST_DATABASE_URL; the suite refuses any database whose name does not
# start with `melodee_test`, so a typo cannot drop a real database.

set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
command="${1:-run}"
shift || true

if [ "$command" != "run" ] && [ "$command" != "evidence" ] && [ "$command" != "exec" ]; then
  printf 'usage: %s run [cargo args...] | evidence [args...] | exec <command...>\n' "$0" >&2
  exit 2
fi

if [ -n "${MELODEE_TEST_DATABASE_URL:-}" ]; then
  printf 'dev-db: using the supplied MELODEE_TEST_DATABASE_URL (must be disposable)\n'
  url="$MELODEE_TEST_DATABASE_URL"
else
  if ! command -v initdb >/dev/null 2>&1; then
    printf 'dev-db: initdb is not installed; PostgreSQL 15+ server binaries are required to create a disposable cluster\n' >&2
    exit 2
  fi

  workdir="$(mktemp -d "${TMPDIR:-/tmp}/melodee-test-pg.XXXXXX")"
  PGDATA="$workdir/data"
  PGHOST="$workdir/socket"
  PGPORT="${MELODEE_TEST_PG_PORT:-55432}"
  mkdir -p "$PGHOST"

  cleanup() {
    if [ -f "$PGDATA/postmaster.pid" ]; then
      pg_ctl -D "$PGDATA" -m immediate stop >/dev/null 2>&1 || true
    fi
    rm -rf "$workdir"
  }
  trap cleanup EXIT INT TERM

  initdb -D "$PGDATA" -A trust -U melodee --no-sync >/dev/null
  pg_ctl -D "$PGDATA" -w -l "$workdir/server.log" \
    -o "-k $PGHOST -p $PGPORT -c listen_addresses='' -c fsync=off" start >/dev/null
  url="postgres://melodee@127.0.0.1:$PGPORT/melodee_test_root?host=$PGHOST"
  createdb -h "$PGHOST" -p "$PGPORT" -U melodee melodee_test_root
  export MELODEE_TEST_DATABASE_URL="$url"
fi

cd "$repo_root"
case "$command" in
  run)
    # No arguments means the original database suite; explicit cargo args let a
    # caller run another database-backed suite (e.g. `run --test ingest`).
    if [ "$#" -eq 0 ]; then
      set -- --test database
    fi
    if command -v cargo-nextest >/dev/null 2>&1; then
      cargo nextest run "$@"
    else
      cargo test "$@"
    fi
    ;;
  evidence)
    python3 scripts/db-footprint.py "$@"
    ;;
  exec)
    if [ "$#" -eq 0 ]; then
      printf 'dev-db exec: a command is required\n' >&2
      exit 2
    fi
    "$@"
    ;;
esac
