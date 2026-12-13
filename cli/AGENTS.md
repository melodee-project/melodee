# Melodee CLI contributor and coding-agent instructions

Read [PRD](design/PRD.md), [SPEC](design/SPEC.md), [IMPLEMENTATION](design/IMPLEMENTATION.md), [STATUS](design/STATUS.md), and [START-HERE](design/START-HERE.md). Read the current API component design (`api/`) and actual native contract before implementing any dependent operation. Respect later owner instructions. Do not modify another component's source, commit, push, deploy, release, or touch production without explicit authorization; the repository-server commit convention applies.

## Non-negotiable invariants

- API only; no PostgreSQL driver, direct Catalog writes, direct access to Storage Volumes, or second identity resolver. Never store binary objects in a Melodee database.
- Native domain nouns are Artist, Release, Track, Credit, Media Asset, Release Membership. Historical field names remain at the adapter boundary only.
- Canonical Track IDs are opaque and instance-scoped; membership and playlist occurrence IDs are different. Never infer cross-instance identity from equal IDs or titles. Preserve deliberate repeated entries and ordering. Never auto-substitute an original Artist's Track for a concert cover.
- Preserve all unresolved items, user mapping, intent and provenance. No credentials, privileged roles, lock flags, or account linkage in ordinary state imports. No destructive replace on partial matching. Preview does not authorize apply. Stable operation identity and revision checks are server responsibilities; client preserves those tokens.
- No plaintext tokens in configuration, arguments, stdout, logs, fixtures or screenshots. Auth flow is upstream S3-03/V06–V07-dependent. No custom crypto or guessed endpoints. Never disable TLS verification. Do not send secrets on non-loopback HTTP. Treat URLs, API content and source files as untrusted.
- Never fake readiness, a contract handshake, test execution, a canonical match, a successful import, or production qualification. Mock servers are only test infrastructure.
- No real personal exports in source control. Bounded synthetic fixtures exercise quoting, Unicode, invalid data, ambiguity, replay, and failure windows. No external lookup during import unless an explicit separate user-authorized workflow exists.
- JSON output on stdout; errors/progress on stderr; stable exit codes, no hidden prompts. No nondeterministic network calls in unit tests. Test HTTP using a controlled local fixture; integration qualification against the actual API is separate.
- `design/` holds PRD, SPEC, IMPLEMENTATION, ROADMAP, ADRs and engineering evidence; `docs/` is user-facing. Update the README when commands actually work, never advertise unimplemented features.
- Read the authoritative [ADR policy and complete index](../design/ADR/README.md)
  and the [mandatory ADR template](../design/ADR/0000-template.md) before
  implementing; the canonical records refine, not replace, upstream decisions.
  This component inherits the root ADR policy without weakening it and keeps no
  ADR directory or component index: a CLI decision that meets the root
  `AGENTS.md` ADR criteria is recorded directly in the single flat
  `../design/ADR/` directory with the next global identifier and added to the
  single index in the same change. Never restart numbering or duplicate a record.

## Quality gate and handoff

Before every completion claim or commit handoff, run the full `python3 scripts/do-prechecks.py` gate against the final candidate. Generate and review `Cargo.lock` before the first gate; all Cargo build/test/lint commands use `--locked`. No reduced-coverage success. Record command, exit, literal RESULT, pass/fail counts, warnings and scope. Missing toolchain, failed formatting, absent lock, build/test failure, dependency audit debt or missing packet-specific required test is a blocker for the applicable verification/release claim. Report implementation, automated verification and real-world qualification independently. A prototype or successful mock is not full S1-06 evidence.

Inspect existing changes; select eligible work by dependency; implement and test; update ledger/evidence/`cli/CHANGELOG.md` (Unreleased section; mandatory for every command, flag or behaviour change)/docs; run gate; hand off to authorized repository server. Continue independent eligible work rather than waiting for an unrelated real-world qualification gate. Never claim tests passed if unavailable. Do not create commits yourself. See [bootstrap evidence](design/evidence/BOOTSTRAP.md).
