# Melodee owner testing quickstart — corrected owner-testing blockers

> **Scope:** this procedure builds a disposable, loopback-only synthetic
> installation. The two material blockers from the second independent review
> (DATA-02/DATA-11 equivalent reimports and DATA-08/KF-02 stale worker/deadlock)
> are corrected on the tested working tree. That unblocks carefully scoped small
> copied-music testing on an isolated local instance; it does **not** authorize
> NAS-backed testing, a real production installation or a full library import, and
> it does not make the branch merge- or release-ready. Do not point an
> unqualified instance at the owner's real library or production database.

Tested source: `04a0956a6833a07be508c7db88e048b72da2ff79` plus the uncommitted
corrective working tree recorded in
[`SOURCE-IDENTITY.json`](SOURCE-IDENTITY.json). Repository:
`/home/steven/src/melodee-project/melodee`.

## 1. Prerequisites

Linux x86_64 with Docker Engine + Compose v2, Python 3.11+, Node 22, `openssl`,
`curl`, `ffmpeg`, `ffprobe`, `fpcalc`, and several GiB of build space outside a
small `/tmp`.

```sh
cd /home/steven/src/melodee-project/melodee
npm --prefix website ci
git status --short --branch
```

The working tree is intentionally dirty on the corrective branch. Do not edit
source, run SQL against the application, disable authentication, disable TLS
validation or make directories world-writable.

## 2. Build and start a fresh disposable instance

Choose a new lowercase run ID:

```sh
cd /home/steven/src/melodee-project/melodee
RUN=owner-local-01
python3 scripts/qualification.py prepare --run "$RUN"
python3 scripts/qualification.py firstrun --run "$RUN"
```

`prepare` builds four local images without publishing. `firstrun` creates a
unique Compose project/network/database/storage/ports, applies migrations,
registers storage, generates six synthetic Tracks and runs 40 installation and
journey checks including sign-in, ingestion, artwork, ranged streaming,
duplicate handling and restart persistence.

Read the assigned ports from the final output (defaults are usually application
`https://<RUN>.localhost:18443/admin/`, mailbox `http://127.0.0.1:18025`). Record
non-secret values:

```sh
RUN=owner-local-01
QDIR="$PWD/dev/qualification/$RUN"
PROJECT=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["project"])' "$QDIR/state.json")
HOST=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["hostname"])' "$QDIR/state.json")
EDGE=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["edgePort"])' "$QDIR/state.json")
MAIL=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["mailpitPort"])' "$QDIR/state.json")
ORIGIN="https://$HOST:$EDGE"
```

## 3. TLS and sign-in

Use the generated CA; never bypass certificate validation.

```sh
curl --resolve "$HOST:$EDGE:127.0.0.1" --cacert "$QDIR/secrets/ca/dev-ca.crt" "$ORIGIN/readyz"
```

For a browser, import `$QDIR/secrets/ca/dev-ca.crt` as a trusted development
authority (or use the generated certificate SPKI pin). Sign in at
`$ORIGIN/auth/login` as the synthetic `dev-verify@melodee.localhost`, then read
the newest sign-in message at `http://127.0.0.1:$MAIL`.

## 4. Rehearse the corrected shared-byte journey

```sh
python3 scripts/owner_testing_rehearsal.py --run "$RUN"
```

This is non-destructive and uses only generated media. It exercises conflict
review, an approved distinct Track sharing bytes, third/subsequent equivalent
reimports, independent favourites, reference-aware catalog state, streaming,
worker cancellation/retry and restart persistence. The result is written under
`$QDIR/owner-testing-rehearsal.json`.

## 5. Then test a small copied collection

Only after the synthetic run and rehearsal pass:

- start with a **small duplicated subset** of your own collection;
- use the registered local storage volume only;
- keep the instance loopback-only and unique;
- watch ingestion reviews, worker logs, storage readiness and restart
  persistence;
- keep a backup before each larger step.

Known limitations that still apply: delayed cross-app browser refresh can force
reauthentication (SEC-07); large-state import is capped (DATA-25); NAS/NFS,
large real-media, endurance, live providers and off-host recovery remain
unqualified. See
[`REMAINING-LIMITATIONS.md`](REMAINING-LIMITATIONS.md).
