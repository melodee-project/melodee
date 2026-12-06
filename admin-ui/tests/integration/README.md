# Disposable real-stack integration

This suite runs the actual administration UI against the pinned `melodee-api`
binary and a throwaway PostgreSQL cluster, not the fixture API. It creates a
bootstrap administrator session through the documented browser cookie boundary
and uses synthetic metadata plus a small synthetic object file. No production
media, NAS, database, account, provider or credential is touched.

## Prerequisites

- `initdb`, `pg_ctl`, `createdb`, `psql` (PostgreSQL 15+).
- A pinned API 1.0.1 build at `/tmp/melodee-api-pinned-target/debug/melodee-api`
  (override with `MELODEE_API_BIN`). A 1.0.0 binary serves a different contract
  and fails the drift assertion; build it from the pinned commit without
  touching the sibling worktree:

  ```bash
  cd ../melodee-api
  rm -rf /tmp/melodee-api-pinned /tmp/melodee-api-pinned-target
  mkdir -p /tmp/melodee-api-pinned
  git archive f77dba9ea1b85bece26cb72b19088f3f41087371 | tar -x -C /tmp/melodee-api-pinned
  cd /tmp/melodee-api-pinned
  CARGO_TARGET_DIR=/tmp/melodee-api-pinned-target cargo build --bin melodee-api
  ```

- Node dependencies installed in this repository (`npm ci`).

## Run

```bash
bash tests/integration/run.sh
```

The script:

1. creates a temporary PostgreSQL cluster on a unix socket and loopback-only
   API port (default 18080) plus two temporary Storage Volumes with valid
   `volume_id=` markers and a synthetic object file;
2. applies the pinned migrations, provisions the first administrator and
   completes the one-time bootstrap challenge over the browser cookie path;
3. seeds two Artists, two Tracks, a Release membership, a second account, a
   media asset/location and a genre;
4. starts the real API and a Vite server whose `/api` proxy points at it;
5. runs Playwright against the real API with the browser session cookie in two
   phases: every session-preserving spec first, then the `@destructive`
   session-invalidation check, which signs out and would otherwise revoke the
   one bootstrap session later specs depend on; and
6. stops the API/Vite/PostgreSQL processes and removes the temporary tree
   (unless `MELODEE_KEEP_INTEGRATION=1`).

Exit code is the combined Playwright status. On failure the tail of the API and
Vite logs is printed. Passing Playwright arguments (for example
`--grep "bounded catalog"`) runs one explicit selection instead of the two
phases, so the caller owns the ordering. Set `MELODEE_KEEP_INTEGRATION=1` to
retain the workspace for inspection.

## Verified by the suite

- anonymous access to a protected route is replaced by the dedicated Auth UI
  with a sanitized same-origin continuation, no administration shell and no
  protected read;
- the authenticated shell reads real capabilities and the served OpenAPI hash
  matches the pinned contract;
- seeded Track/Release reads, selected-row enrichment and genre values;
- account disable/enable, capability grant/revoke and server-enforced `403` when
  a capability is removed, then restoration;
- enqueue normalize returns a durable job, job detail reads the real API and the
  selected job’s SSE stream connects;
- schedule create (past next-run), global run-due and soft retire;
- storage asset read, quarantine/release and a real cross-volume move that the
  worker completes (the asset’s volume and relative path are re-read);
- Track lock create/release and a real merge with a server merge-journal id;
- automation credential issue (one-time secret) and exact revocation;
- immutable report snapshot capture and a server-confirmed correction dry run
  with apply disabled;
- notification test is surfaced as queued or explicitly rejected, never assumed
  delivered.

## Limits

- This is disposable synthetic qualification, not production qualification.
- The test does not use real audio, NAS/NFS semantics or production providers; it
  does not prove media decoding or real artwork-provider acquisition.
- It proves the UI against the pinned API commit `0267c458…` and OpenAPI `1.0.1`
  only. A different served contract must be re-pinned and re-run.
- This suite does not start the Auth UI; it asserts the automatic redirect and
  sanitized continuation. The full magic-link/passkey handoff is exercised
  against the running local development installation by
  `melodee/scripts/dev_auth_boundary.mjs`.
