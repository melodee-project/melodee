# C7 — distribution readiness

C7 prepares Linux x86_64 and ARM64 release artifacts without publishing, tagging
or deploying. The application uses CalVer `YYYY.M.PATCH` (unpadded month, patch
from zero) and declares the native API contract separately.

## CalVer and metadata

- `VERSION` = `2026.11.0-rc.1` (truthful release-candidate for the actual
  2026-11 build; no artificial future date).
- `Cargo.toml`, `Cargo.lock` and `release/metadata.json` agree.
- `scripts/release-version.py --check` validates the CalVer shape, package/lock
  agreement, metadata, the supported contract `>=1.0.0 <2.0.0`, the pinned
  contract `1.0.0`, and `published: false`.
- `melodee --version` reports the CLI CalVer and, on following lines, the pinned
  and supported API contract. `melodee version -o json` reports
  `cli_version`, `api_contract`, `supported_api_contract`, `api_major`,
  `pinned_contract_sha256` and release channel separately.

## Packaging

`scripts/package-release.sh`:

1. builds `--locked --release` with `CARGO_INCREMENTAL=0`,
   `SOURCE_DATE_EPOCH` and `--remap-path-prefix`;
2. stages `bin/melodee`, README/LICENSE/CHANGELOG/VERSION, docs, release metadata
   and bash/zsh/fish/elvish/PowerShell completions;
3. writes an internal `SHA256SUMS`;
4. creates a deterministic `.tar.gz` (sorted names, fixed owner/group/mode,
   fixed mtime, `gzip -n`) and outer checksum;
5. rebuilds the deterministic source archive and a combined `dist/SHA256SUMS`.

`scripts/package-source.sh` uses the same deterministic archive rules.

Verification:

```bash
SOURCE_DATE_EPOCH=0 ./scripts/package-release.sh
./scripts/package-release.sh --check
sha256sum -c dist/SHA256SUMS
```

The full quality gate runs the packaging check. Reproducibility is additionally
proven by two independent runs and `cmp`; the procedure is in
[release/README](../../release/README.md).

Latest verified artifacts (`SOURCE_DATE_EPOCH=0`, 2026-11-30):

| Artifact | SHA-256 |
|---|---|
| `melodee-cli-2026.11.0-rc.1-linux-x86_64.tar.gz` | `f3504e546f531b82e4db9394babae71471476391c0cd76ea9ac56abbbe22caf3` |
| `melodee-cli-2026.11.0-rc.1-source.tar.gz` | see the generated `dist/SHA256SUMS` (the source archive digest changes with every tracked edit) |

Two consecutive binary packaging runs produced the identical binary archive
digest. The packaged `bin/melodee` was extracted and executed: `--version` and
`version -o json` report CalVer `2026.11.0-rc.1` and API contract `1.0.0`
separately.

## Platform qualification

| Target | Build/package | Native execution | Status |
|---|---|---|---|
| `x86_64-unknown-linux-gnu` | yes | yes on the owner host | **qualified for packaging + execution** |
| `aarch64-unknown-linux-gnu` | script prepared (requires target toolchain) | no ARM64 hardware/runtime available in this session | **not runtime-qualified** |
| macOS / Windows / musl | not targeted | no | **not advertised** |

ARM64 must be qualified by executing the built archive on ARM64 Linux
(`bin/melodee --version`, `version -o json`, `doctor`, a disposable live suite) and
recording host, kernel, glibc and toolchain. A cross-build alone is not runtime
qualification. No cross-built ARM64 artifact is claimed as tested.

## Supply chain and security

- The reviewed `Cargo.lock` is committed; all Cargo steps use `--locked`.
- `cargo deny` checks licences, bans, sources and RustSec advisories; the gate
  fails on advisories or warnings.
- There is no TLS bypass, no credential in config/arguments/stdout/logs and no
  plaintext credential-store fallback.
- Signing is **prepared, not performed**: checksums are mandatory, metadata
  records `prepared-not-signed`, and the procedure uses an operator-supplied key.
  No key, token or channel credential is in the repository.
- Publication is deliberately absent: no crates.io, GitHub Release, container
  image, package repository or deployment. The version must never be reused for
  a different artifact once published.

## Installation, upgrade and rollback

[Installation](../../docs/installation.md) covers binary/source install,
completion installation, the systemd-creds 256+ prerequisite, checksum
verification, atomic versioned upgrade and rollback. [Release preparation](../../release/README.md)
covers artifacts, reproducibility, platform qualification and signing
preparation.

## CI

`.github/workflows/ci.yml` runs the complete unfiltered gate on the pinned
toolchain. `.github/workflows/release-verify.yml` builds and verifies the Linux
x86_64 archive without publishing; an optional ARM64 job runs only when an
operator has configured an ARM64 runner. CI is verification only, never a release
or deployment.
