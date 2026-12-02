# Dependency and media-tool licensing review

This is an engineering review, not legal advice or a distribution approval.

## Rust dependency graph

`cargo deny check licenses bans sources advisories` runs in the completion gate
against the resolved `Cargo.lock`. `deny.toml` permits the permissive licences the
project relies on (MIT, Apache-2.0, BSD variants, ISC, Unicode-3.0, Zlib and
similar) and denies copyleft licences in the Rust graph. The gate currently passes
with no licence, ban, source or advisory findings.

Key runtime components and licences (from their crates):

| Component | Purpose | Typical licence |
|---|---|---|
| `axum`, `tokio`, `tower`, `hyper` | HTTP/runtime | MIT |
| `sqlx` | PostgreSQL access | MIT/Apache-2.0 |
| `serde`, `serde_json` | serialization | MIT/Apache-2.0 |
| `sha2`, `getrandom`, `base64` | digests, entropy, cursors | MIT/Apache-2.0 |
| `lettre` | SMTP | MIT/Apache-2.0 |
| `reqwest` + `rustls` | provider/Telegram HTTPS | MIT/Apache-2.0 |
| `jsonwebtoken`, `passkey-auth` | OIDC/passkey verification | MIT/Apache-2.0 (review transitives) |
| `image` | artwork derivative decoding | MIT/Apache-2.0 (review codec licences) |
| `tracing`, `tracing-subscriber` | logging | MIT |
| `ciborium`, `ed25519-dalek` (tests) | WebAuthn fixtures | MIT/Apache-2.0 |

Run `cargo deny check` with network access before a release; the advisory/advisory
database check requires connectivity.

## Media tools

The runtime image installs Debian packages rather than bundling builds:

| Tool | Use | Licence concern |
|---|---|---|
| FFmpeg/`ffprobe` (`ffmpeg` package) | inspection, decode verification, normalization | Debian's build enables GPL components; redistributing the image may trigger GPL obligations. **Decision required before publishing an image**: either distribute a documented GPL-compatible image or build an LGPL-only FFmpeg and disable GPL features. |
| `fpcalc` (`libchromaprint-tools`) | fingerprint evidence | Chromaprint is LGPL-2.1+; dynamic linking is compatible with the package approach, but record attribution and version. |

Local execution, tests and disposable deployments are permitted while the
distribution decision is open. This repository's own source is MIT (`LICENSE`).

## Base images

`rust:1.100-bookworm` is used only for building; `debian:bookworm-slim` is the
runtime base. Both are pinned by tag here; a release must pin digests and record
them. Debian package licences (`ffmpeg`, `libchromaprint-tools`,
`ca-certificates`, `curl`) must be included in the distribution review.

## Status

* Rust licence/advisory gate: **PASS** on the resolved lockfile.
* FFmpeg/chromaprint redistribution: **OPEN** (validation V12/V20; owner/licensing
  decision required before publishing an image).
* Multi-arch and SBOM generation: **not implemented**.
