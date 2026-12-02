# Bootstrap and verification evidence

## Creation environment (historical, superseded)

The initial source bundle was authored in an environment without `rustc` or
`cargo`; a connection attempt to `static.rust-lang.org` failed DNS resolution.
No lockfile could be generated there and no build, lint, test or live contract
check could run. That is why the original bootstrap text reported a failing gate:
it was an environment limitation, not a code result.

Original bootstrap gate output (creation environment, exit 1):

```text
10 checks: 4 passed, 6 failed, 0 skipped, 0 warnings; 0.01s
RESULT: FAIL
```

Upstream at that time reported S1-01 through S1-04 VERIFIED and S1-05/S1-06
NOT_STARTED. It has since moved: S1-05 is VERIFIED at packet scope. The current
contract position is recorded in [C3-BLOCKERS](C3-BLOCKERS.md) and the observed
routes in [contracts/api-v1.observed.md](../../contracts/api-v1.observed.md).

## Owner-host verification (current)

The pinned toolchain is installed and the lockfile is reviewed and in source
control. The complete gate now runs on the owner host; the literal final output
and all command results are recorded in [VERIFICATION](VERIFICATION.md).

Summary at this checkpoint:

- `cargo fmt`, `cargo clippy --locked --all-targets -D warnings`, locked build and
  locked tests pass.
- C2B schema-1 verification was qualified read-only against the authoritative
  export; aggregate results are in [C2B-LEGACY](C2B-LEGACY.md).
- C3–C6 are implemented against the pinned OpenAPI 1.0.0 artifact and qualified
  against a clean disposable real API; see [C3-IMPLEMENTATION](C3-IMPLEMENTATION.md)
  and [S1-06-CLI-PROOF](S1-06-CLI-PROOF.md). C4 device authentication and Linux
  OS credential storage are implemented and live-qualified; browser Auth UI
  approval and independent security review remain external gates. See
  [C4-AUTH](C4-AUTH.md). C6 administrative/reporting coverage is implemented and
  live-qualified; see [C6-ADMIN](C6-ADMIN.md) and [C6-COVERAGE](../C6-COVERAGE.md).
- No upstream repository, production service or real export was modified or
  committed.

The earlier “no toolchain/lockfile” statement must not be repeated as current.
