# ADR 0004 — Native Rust, minimal runtime surface

Status: accepted; compilation, lockfile, dependency/licence policy and the complete gate have been exercised on the owner host.

Use Rust edition 2024, same 1.100.1 toolchain as upstream, one crate with module boundaries, Clap, synchronous Reqwest/Rustls and maintained serializers. Initial commands do one short request or local operation; no direct async runtime or terminal UI framework required. Prefer simple key/value reporting and shell-friendly output. Reconsider async, typed table rendering or workspace only on measured need. Retain lockfile and run full prechecks; unit/controlled HTTP tests require no real service or PostgreSQL. MIT direction follows upstream; owner confirms publication. Consequence: the reviewed `Cargo.lock` is required; advisories found in `zip 2.6.1` forced an upgrade to `9.9.0`. No async runtime or workspace split is justified by measured need yet.
