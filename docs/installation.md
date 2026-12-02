# Install Melodee

**Availability:** the distribution lock in this repository is still `starter`
(no published image pins). A release installation therefore stops at the
pinned-verification gate. A maintainer-approved **local candidate** built from
this repository can run the same first-run path for qualification; see
[Local candidate qualification](#local-candidate-qualification). Do not invent a
tag, digest, hostname or SQL step.

## Prerequisites

- One Linux host with Docker Engine and Compose v2.24+. Qualify the exact host
  and architecture before release; both `linux/amd64` and `linux/arm64` are
  declared targets.
- Python 3.11+, Git and a shell on the host.
- A DNS hostname reachable by browsers and clients and a certificate trusted by
  every client, or a private LAN/VPN name with an internal CA installed on the
  clients. Automatic ACME is not included; manual TLS is supported.
- A mounted library directory and a mounted inbound directory (normally a
  subdirectory of the library), with group write access for the non-root API.
- A sign-in method: WebAuthn on the configured hostname (passkeys write protected
  objects to the registered Storage Volume) or SMTP email.

Do not use public port-forwarding as an initial installation strategy.

## Prepare

```sh
git clone https://github.com/melodee-project/melodee.git
cd melodee
python3 scripts/system.py configure --hostname music.example.test
```

`configure` writes a private `.env` (mode 0600) with a generated database
password and creates:

```text
./data/library        mode 2770, group MELODEE_STORAGE_GID (default: your gid)
./data/inbound        mode 2770, group MELODEE_STORAGE_GID
./secrets/tls         mode 0700
./cli-work            mode 0700
```

The setgid bit makes files created by the API inherit the shared storage group.
The API image runs as its own unprivileged user and joins that group through
`MELODEE_STORAGE_GID`; no container runs as root and no world-writable directory
is needed. Place the certificate chain and private key at
`secrets/tls/fullchain.pem` and `secrets/tls/privkey.pem` (key mode 0600).

To use a NAS or another host path, mount it first, then point
`MELODEE_LIBRARY_PATH` / `MELODEE_INBOUND_PATH` at it in `.env` and set
`MELODEE_STORAGE_GID` to the numeric group that owns the mount. Ownership is
never changed automatically. If `Preflight` reports a group or write failure, fix
the mount's group/permissions; never use `chmod -R 777`.

Root-squash / `all_squash` NAS exports must map writes to the configured group or
must be exported with a dedicated no-root-squash policy for the API identity.
A mount that disappears behind an existing directory cannot be detected by the
preflight path checks; stop writers and restore the mount before continuing.

## Install

```sh
python3 scripts/system.py preflight
python3 scripts/system.py install
python3 scripts/system.py status
```

`install` performs the complete first-run lifecycle and is safe to resume:

1. Pull the pinned images (`docker compose pull`).
2. Start PostgreSQL and wait for health.
3. Prove the **non-root API identity** can write the library, inbound and private
   state paths (`docker compose run --rm --entrypoint sh api ...`). A failure
   names the path and the expected group/mode.
4. Apply pending migrations with the candidate API image and require
   `migrate --check --require-current`.
5. Initialise and register `/media/library` as the first Storage Volume with
   `melodee-api storage init`. The on-disk `.melodee-volume` marker decides the
   identity; a mismatched marker or foreign path is refused.
6. Start the API, Admin UI, Auth UI and edge, then wait for `/readyz` to report a
   writable registered volume.
7. Print the exact first-administrator command.

After a partial failure, run `python3 scripts/system.py install --resume`. It
re-applies migrations, re-runs the idempotent registration and reports an already
registered volume instead of replacing it. `install` never deletes or adopts
another project's containers, volumes or networks. Do not retry by deleting the
database or media; never use `docker compose down -v` as troubleshooting.

Inspect or repeat individual steps:

```sh
python3 scripts/system.py storage-check     # container-identity write probe
python3 scripts/system.py storage-init --name Library --kind local
python3 scripts/system.py ready             # wait for /readyz
```

## First administrator and sign-in

Run in a private interactive terminal on the Docker host:

```sh
python3 scripts/system.py bootstrap --name "Administrator"
```

The API prints a one-time challenge. Open
`https://<MELODEE_HOSTNAME>/auth/bootstrap`, enter it, then enrol a passkey or a
verified email contact. No default account, password, test credential or public
signup exists. Keep the challenge out of logs, tickets and chat.

Confirm the supported checks:

```sh
python3 scripts/system.py smoke   # HTTPS liveness, readiness, auth and admin routes
```

`smoke` is deliberately shallow. Use the local-candidate qualification for
authenticated journeys; it is not a substitute for a browser, API contract,
authorization or playback test.

## Local candidate qualification

The distribution lock has no published pins. To qualify the current source
without publishing:

```sh
python3 scripts/qualification.py prepare --run qa-1   # builds and records local candidate IDs
python3 scripts/qualification.py firstrun --run qa-1
```

`prepare` builds the four first-party images from this repository, records the
image ID, source revision/dirty flag and source-content SHA-256, and deploys them
by image ID into a unique disposable project, network, volume namespace and port
range with synthetic media. `candidate.py verify` proves that a tag still
resolves to the recorded artifact. See
[`design/evidence/qualification/`](../design/evidence/qualification/) for the
retained results. This is local qualification, not publication or production
support.

## Maintenance

[Operations](operations.md), [backup and recovery](backup-restore.md),
[upgrades](upgrades.md) and [supply chain](supply-chain.md) describe the supported
procedures. Keep `.env`, the exact pinned manifest, every registered volume and
the database protected together.
