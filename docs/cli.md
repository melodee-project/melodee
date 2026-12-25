# Bundled command-line interface

The CLI is part of every distribution release and pulled during installation.
It runs on demand; do not use `docker compose --profile tools up`. The `./melodee`
launcher runs the pinned CLI image with `--rm --no-deps`, a host-user UID/GID,
private workspace and a TLS-validated server URL. It passes the argument vector
without shell interpolation. It does not mount the database, media, Docker socket,
host keyring or home directory. It is not a privilege boundary: Docker host
operators are already trusted.

```sh
./melodee --help
./melodee doctor
./melodee server status -o json
```

The local `cli-work/` directory is mapped to `/workspace`. Input and output paths
passed to CLI commands must be container paths relative to this workspace, e.g.
`/workspace/playlist.json`. Files created by the default launcher are owned by the
invoking host UID/GID. Separate installations/operators should use separate private
workspaces and appropriate host permissions.

## Authentication and credential storage

Interactive login requires Linux user-scoped `systemd-creds` 256+ with no
plaintext fallback. The packaged Debian CLI container does **not** include
systemd, so the container launcher is **automation-only**: `auth login` fails
during the credential-store preflight, before any one-time device code or magic
link is requested. The error names the missing backend instead of reporting a
transport failure. Use the native Linux binary for interactive login and stored
sessions; use scoped automation credentials for the container.

Create automation credentials through the authorized account UI and reference
them only through a private file (`0600`) in the CLI workspace, never a command
argument:

```sh
./melodee --token-file /workspace/token favorite list
./melodee --token-file /workspace/token admin jobs list --state failed
./melodee --token-file /workspace/token playlist list   # listener.read scope
```

The token must carry the scope the command needs (`catalog.read`,
`operations.read`, `listener.read|write`, `providers.read|write`, and so on) and
the account must hold the matching capability for administrative routes.
Automation tokens cannot substitute for the delivery-notification and
account-security routes that remain session-only. Token files are rejected unless
they are regular, non-symlink and private, and the token is never printed.

`./melodee doctor` reports the credential backend and its availability without
printing a credential. The `./melodee` launcher runs the pinned CLI image with
`--rm --no-deps`, a host-user UID/GID, a private workspace and a TLS-validated
server URL; it passes the argument vector without shell interpolation. It does
not mount the database, media, Docker socket, host keyring or home directory, and
it is not a privilege boundary: Docker host operators are already trusted.

## Administrative Artist merge

The Artist merge is one-way: the source Artist and absorbed Releases are
hard-deleted with no redirect, the source name remains a historical alias, and a
saved mapping report is kept. Preview first, then supply one mapping for every
live source Release. A mappings file is a JSON array of
`{"sourceReleaseId": "...", "targetReleaseId": "..."}` objects; a
`targetReleaseId` of `null` moves that Release under the target Artist.

```sh
./melodee admin catalog artist merge-preview ID --target-artist-id ID
./melodee admin catalog artist merge ID --target-artist-id ID --reason TEXT --mappings-file FILE --yes
./melodee admin catalog artist merges
./melodee admin catalog artist merge-show ID
```

`artist merge` requires `--yes`, and `--reason` must be 3–500 characters. See
[Operations](operations.md#administrative-artist-merge-adr-0074) for the merge
semantics.

## Inbound drop health

`melodee admin drop-janitor` triggers the ADR-0067 drop janitor through the
published admin job surface and prints its bounded dry-run report. It is
report-only unless the server owner enabled enforce mode; the command never
turns enforce on by itself.

```sh
# Trigger a run for the only active volume and print the report.
./melodee admin drop-janitor

# Choose a volume explicitly, or print the latest stored report without running.
./melodee admin drop-janitor --volume <volume-id> --latest

# Request enforce mode (requires the server switch and explicit --yes).
./melodee admin drop-janitor --volume <volume-id> --enforce --yes
```

The first run records directory signatures; a second run classifies them as
quiescent. See [Operations](operations.md#drop-cleanup-drop-janitor).

## Private certificate authority

An installation whose HTTPS edge uses a private CA can give the CLI the CA bundle
without disabling verification:

```sh
# Host path to a PEM bundle containing the CA certificate(s), no private key.
MELODEE_CA_FILE=/etc/melodee/private-ca.pem ./melodee doctor
MELODEE_CA_BUNDLE=/etc/melodee/private-ca.pem ./melodee server status -o json
```

The launcher validates the host path (absolute, regular file, not a symlink, not
group/world writable, certificates only), mounts it read-only at
`/run/melodee-ca/ca.pem` and forwards `MELODEE_CA_FILE` to the CLI. The bundle is
separate from the proxy's private signing key and is never copied into the image,
the workspace or a build layer. Only one of `MELODEE_CA_FILE`/`MELODEE_CA_BUNDLE`
may be set. Inside the container, `--ca-file /run/melodee-ca/ca.pem` is equivalent.

Certificate verification and hostname validation always stay enabled; the bundle
only adds roots. A wrong CA, a hostname mismatch or an untrusted certificate fails
with a TLS error, and there is no `--insecure` flag or environment setting that
disables validation. The native binary accepts the same `MELODEE_CA_FILE`
(and `SSL_CERT_FILE`) variables for an operator-managed trust bundle.

UID/GID behavior, TTY passthrough and import/export remain release-qualification
gates; the x86_64 container path is exercised where the runtime is available.

A fully pinned disposable candidate requires `./melodee --system-candidate ...`.
This is not a switch to bypass authentication or trust verification.


## Curations

Curation administration uses the same native API and capability/scope rules as
other administrative commands. The CLI never reads PostgreSQL or media storage
directly.

```sh
# Create a reviewed import from a URL, paste, CSV/TSV/JSON/Markdown/HTML or XLSX.
melodee admin curation import --url "https://example.test/ranked.html" --preview
melodee admin curation import --file ranked.csv --preview

# Review and publish the exact revision.
melodee admin curation preview IMPORT_ID
melodee admin curation apply IMPORT_ID --revision 1 --yes

# Inspect and manage Curations, references and editions.
melodee admin curation list
melodee admin curation get CURATION_ID
melodee admin curation show CURATION_ID --top 10 --status missing
melodee admin curation edition-list CURATION_ID
melodee admin curation archive CURATION_ID --revision 4 --yes

# Deduplicated missing Releases: JSON or exact four-column CSV.
melodee admin reports curation-missing --min-curations 2 -o csv --out missing.csv
```

Complex bodies (reference merge, qualification policy, preference and source
updates) are supplied with `--data-file FILE`; mutations require `--yes`.
See [Curations](curations.md) for the model, Acclaim arithmetic, permissions,
matching and network policy.


### Acclaim, cards and extended reports

```sh
melodee admin reports acclaim --limit 10 --min-support 2
melodee admin reports acclaim --score-scope selected --curation-id CURATION_ID
melodee admin curation explain REFERENCE_ID
melodee admin curation release-cards RELEASE_ID --include-historical
melodee admin curation artist-cards ARTIST_ID
melodee admin reports curation-overview
melodee admin reports curation-completion
melodee admin reports curation-overlap
melodee admin reports curation-plan --budget 10 --strategy smallest-gaps
melodee admin curation reconcile --preview
melodee admin curation recalculate --yes
melodee admin curation view-list
```

Curation report commands return JSON; use `--out` to write it to a file. Selection
and permissions are described in [Curations](curations.md).
