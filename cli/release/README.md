# Release preparation

The application uses Calendar Versioning `YYYY.M.PATCH` with an unpadded month and
a patch sequence starting at zero, per the ecosystem ADR-0016. The application
version is independent of the native API contract; the supported API contract is
declared separately in [`metadata.json`](metadata.json).

Current CLI source version: **2026.12.2** (see `VERSION` and
`release/metadata.json`). Native release archives are **not published or signed**,
and no crates.io, GitHub release or package repository publication exists for
them. The CLI container image is published as part of the product distribution
whose digests are recorded in `../versions.lock.json`.

## Artifacts

`scripts/package-release.sh` produces deterministic archives under `dist/`:

| Artifact | Contents |
|---|---|
| `melodee-cli-<version>-linux-x86_64.tar.gz` | `bin/melodee`, docs, `VERSION`, release metadata, five shell completions, internal `SHA256SUMS` |
| `melodee-cli-<version>-linux-aarch64.tar.gz` | same, for the ARM64 GNU target |
| `melodee-cli-<version>-source.tar.gz` | deterministic source archive |
| `dist/SHA256SUMS` | checksums for the binary and source archives |

Archives use sorted members, fixed ownership/modes, `SOURCE_DATE_EPOCH` mtimes and
`gzip -n`; the release build sets `CARGO_INCREMENTAL=0` and
`--remap-path-prefix` to remove checkout paths. Build it with:

```bash
SOURCE_DATE_EPOCH=0 ./scripts/package-release.sh
```

Verify an existing archive without rebuilding:

```bash
./scripts/package-release.sh --check
sha256sum -c dist/SHA256SUMS
```

## Reproducibility

Reproducibility is asserted by building the same source twice in independent
target directories with the same toolchain, then comparing archive digests. This
procedure is intentionally separate from the ordinary quality gate:

```bash
SOURCE_DATE_EPOCH=0 CARGO_TARGET_DIR=target/repro-a ./scripts/package-release.sh
cp dist/melodee-cli-<version>-linux-x86_64.tar.gz /tmp/a.tar.gz
rm -rf dist
SOURCE_DATE_EPOCH=0 CARGO_TARGET_DIR=target/repro-b ./scripts/package-release.sh
cmp /tmp/a.tar.gz dist/melodee-cli-<version>-linux-x86_64.tar.gz
```

Cargo, rustc, linker and libc versions must match the pinned toolchain. The
archive digest is the reproducible claim; a binary build on a different toolchain
or architecture is a different artifact.

## Platform qualification

- `x86_64-unknown-linux-gnu`: built, packaged and executed on the owner host; the
  packaged binary reports the CalVer version and API contract.
- `aarch64-unknown-linux-gnu`: packaging support exists, but no ARM64 host or
  runtime is available to this session. A cross-built artifact is **not**
  runtime-qualified. Qualify on ARM64 by running the archive's `bin/melodee
  --version`, `version -o json`, `doctor`, a disposable live suite and the
  completion scripts on that architecture, then record the host/kernel/toolchain.
- macOS, Windows and musl: not advertised.

## Signing preparation

Checksums are mandatory; signatures are prepared but not produced. When the owner
supplies a key and channel:

```bash
# minisign example; never commit or export the secret key
minisign -Sm dist/melodee-cli-<version>-linux-x86_64.tar.gz
minisign -Vm dist/melodee-cli-<version>-linux-x86_64.tar.gz \
  -P "$(cat release/minisign.pub)"
```

`release/metadata.json` records `signing.status = prepared-not-signed`. Do not
replace it with `signed` until a real signature over the exact published digest
exists. The repository contains no signing key, token or channel credential.

## Stop rules

Do not tag, push a native release, publish to crates.io, upload a GitHub release,
push a component image or deploy unless the owner has explicitly authorized that
act. Release execution requires the actual release date; a candidate version must
never be reused for a different artifact. Published product image digests are
recorded in `../versions.lock.json`.
