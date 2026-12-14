# Melodee API fuzz targets

`cargo fuzz` targets for every parser that takes untrusted input without a
database, a filesystem or a network: CUE, NFO, M3U and SFV sidecars, file-name
guesses, MQL text and keyset cursors, genre tags, the domain title/search-key
normalizers (ADR-0087), dynamic-playlist import documents (ADR-0023) and legacy
listener-state exports. Each target asserts only what the parser already
promises: any input yields a value or a structured error, never a panic, a hang
or an unbounded allocation.

This is a dev-only harness in its own Cargo workspace so the API workspace, its
lockfile and its `deny.toml` policy never resolve `libfuzzer-sys`, and so the
API gate on the pinned stable toolchain is unaffected.

## Layout

| Path | Purpose |
| --- | --- |
| `fuzz_targets/<name>.rs` | one target per parser; the name is the target id |
| `seeds/<name>/` | tracked, reviewed seed inputs copied into the corpus on each run |
| `corpus/`, `artifacts/`, `coverage/`, `target/` | local cargo-fuzz output, never committed |

## Running

```sh
make -C .. fuzz                       # every target, FUZZ_SECONDS per target (default 60)
make -C .. fuzz FUZZ_TARGET=mql_query # one target
make -C .. fuzz FUZZ_TOOLCHAIN=nightly-2026-12-12
```

A dated nightly is used for the sanitizer builds; `FUZZ_TOOLCHAIN` defaults to
`nightly`. Found crashes are written to `artifacts/<target>/` and fail the run;
fix the parser, add the crashing input as a seed and a regression test, and do
not delete the target. `.github/workflows/api.yml` builds every target and runs
each for a bounded time on every push and pull request; `scripts/ci-hardening.py`
fails the root gate if a target exists without a workflow entry.

Adding a parser that takes untrusted input means adding a target here and a few
realistic seeds; the inventory check keeps the workflow in step.
