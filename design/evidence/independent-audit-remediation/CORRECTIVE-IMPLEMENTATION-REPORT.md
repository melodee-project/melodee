# Corrective implementation report

Per-action root cause, correction, regression evidence and remaining acceptance requirement. Status names are the current implementation classification; independent acceptance is separate.

## Reopened original actions

### SEC-03 — Set and enforce the authority policy for automation-token issuance and device delegation

- Priority: P1; Gemini: `REOPEN_INCOMPLETE`; Kimi: `ACCEPTED_VERIFIED`; current: **IMPLEMENTED_VERIFIED**.
- Correction: Account/storage/auth diagnostics administration classified interactive-only; operations scopes no longer delegate them; caller delegation still intersected with account capabilities and tested.
- Regression/verification: security::every_published_admin_operation_is_behaviorally_authorized; api_v1::limited_token_never_advertises_or_reaches_account_administration.
- Outstanding: independent reproduction of the original acceptance case.

### SEC-04 — Make administrative route authorization complete and behaviorally testable

- Priority: P1; Gemini: `REOPEN_INCOMPLETE`; Kimi: `REOPEN_INCOMPLETE`; current: **IMPLEMENTED_VERIFIED**.
- Correction: Middleware capability gate before body extraction; OpenAPI-derived behavioral matrix for every admin operation across anonymous/ordinary/admin/automation; inventory drift and unclassified-route negative controls.
- Regression/verification: security::every_published_admin_operation_is_behaviorally_authorized.
- Outstanding: independent reproduction of the original acceptance case.

### SEC-05 — Separate real reauthentication from refresh and enforce sensitive-action policy

- Priority: P1; Gemini: `ACCEPTED_VERIFIED`; Kimi: `REOPEN_INCOMPLETE`; current: **IMPLEMENTED_VERIFIED**.
- Correction: Central recent-auth enforcement for destructive admin families plus existing auth-method step-up; stale, refreshed-only, automation and fresh cases tested.
- Regression/verification: security::sensitive_admin_mutations_require_recent_interactive_proof.
- Outstanding: independent reproduction of the original acceptance case.

### SEC-07 — Resolve the cross-application refresh race and unsupported-lock fallback

- Priority: P1; Gemini: `REOPEN_INCOMPLETE`; Kimi: `REOPEN_INCORRECT_FIX`; current: **IMPLEMENTED_PENDING_QUALIFICATION**.
- Correction: Fallback lease now renews ownership for the full operation and fails closed on lost ownership; the protocol singleton is shared on `globalThis` so duplicate bundled modules cannot own separate refresh callers; the 100 ms-lease/250 ms-response regression passes. Real two-app browser replay remains.
- Regression/verification: session-protocol.test.ts::renews the fallback lease across a response slower than the lease.
- Outstanding: Re-run the original acceptance case plus the new regression named in REGRESSION-TEST-MATRIX.md.

### SEC-10 — Restore the intended Auth response security policy in the composed deployment

- Priority: P1; Gemini: `REOPEN_REGRESSION`; Kimi: `ACCEPTED_VERIFIED`; current: **IMPLEMENTED_VERIFIED**.
- Correction: HSTS repeated in every production location-level add_header context; real nginx verifies /auth, /auth/login, /admin, API and 404 responses.
- Regression/verification: test_edge_routing.py::test_hsts_survives_location_level_add_header_directives.
- Outstanding: independent reproduction of the original acceptance case.

### SEC-11 — Bound anonymous authentication work by trusted source and global capacity

- Priority: P1; Gemini: `REOPEN_INCOMPLETE`; Kimi: `REOPEN_INCOMPLETE`; current: **IMPLEMENTED_VERIFIED**.
- Correction: Admission added to Google nonce/token, device token, invitation accept (plus existing endpoints); device polling bounded; explicit trusted-proxy CIDR config with spoof tests. High-volume replay script not rerun.
- Regression/verification: http::api::tests::forwarding_headers_are_trusted_only_from_configured_proxies; device_attempt_budget_is_atomic_under_concurrency.
- Outstanding: independent reproduction of the original acceptance case.

### SEC-13 — Apply an attempt budget to device approval lookup as well as approval/denial

- Priority: P2; Gemini: `REOPEN_INCORRECT_FIX`; Kimi: `ACCEPTED_VERIFIED`; current: **IMPLEMENTED_VERIFIED**.
- Correction: Per-account advisory lock makes lookup/insert attempt budget atomic; 25-way concurrency admits exactly 10.
- Regression/verification: database::device_attempt_budget_is_atomic_under_concurrency.
- Outstanding: independent reproduction of the original acceptance case.

### SEC-15 — Bound Google JWKS fetches and reuse verification transport safely

- Priority: P2; Gemini: `REOPEN_INCORRECT_FIX`; Kimi: `ACCEPTED_VERIFIED`; current: **IMPLEMENTED_VERIFIED**.
- Correction: JWKS cache lock released across I/O; single-flight fetch; forced refresh cooldown; concurrent unknown-kid and rotation tests.
- Regression/verification: auth::google::tests::{jwks_is_cached_and_key_rotation_refreshes_once, concurrent_unknown_key_ids_trigger_one_forced_refresh}.
- Outstanding: independent reproduction of the original acceptance case.

### SEC-16 — Qualify one-time credential consumption and grant issuance across failures

- Priority: P1; Gemini: `REOPEN_INCORRECT_FIX`; Kimi: `REOPEN_INCORRECT_FIX`; current: **IMPLEMENTED_VERIFIED**.
- Correction: Recovery, device token, magic-link, passkey and invitation finalization are single transactions; unsafe restore helpers removed; rollback and concurrent redemption tests pass.
- Regression/verification: auth_failure_recovery rollback + concurrent redemption tests.
- Outstanding: independent reproduction of the original acceptance case.

### SEC-18 — Expose effective capabilities once and use them for Admin access and navigation

- Priority: P2; Gemini: `REOPEN_INCOMPLETE`; Kimi: `ACCEPTED_VERIFIED`; current: **IMPLEMENTED_VERIFIED**.
- Correction: Principal capabilities intersect account grants with credential scopes; limited token from a privileged account advertises and reaches only its delegated authority.
- Regression/verification: api_v1::limited_token_never_advertises_or_reaches_account_administration.
- Outstanding: independent reproduction of the original acceptance case.

### SEC-20 — Repair native automation route access, including the jobs collection

- Priority: P2; Gemini: `REOPEN_INCOMPLETE`; Kimi: `ACCEPTED_VERIFIED`; current: **IMPLEMENTED_VERIFIED**.
- Correction: Listener state/rating/dislike/genres/autoplay/listening stats and MQL read/validate/execute correctly scoped; positive and negative automation tests.
- Regression/verification: api_v1::automation_scopes_reach_jobs_collection_and_listener_state.
- Outstanding: independent reproduction of the original acceptance case.

### SEC-21 — Verify and enforce private-playlist artwork access and cache boundaries

- Priority: P2; Gemini: `REOPEN_INCORRECT_FIX`; Kimi: `ACCEPTED_VERIFIED`; current: **IMPLEMENTED_VERIFIED**.
- Correction: An active share alone no longer authorizes the global playlist-artwork route; anonymous/unrelated callers get 404; owner 200/304 both carry private,no-store.
- Regression/verification: api_v1::private_playlist_artwork_requires_owner_or_explicit_share.
- Outstanding: independent reproduction of the original acceptance case.

### SEC-26 — Define and enforce the release/test credential boundary

- Priority: P2; Gemini: `REOPEN_INCOMPLETE`; Kimi: `ACCEPTED_ALREADY_RESOLVED`; current: **IMPLEMENTED_VERIFIED**.
- Correction: Test credential parsing/issuance/strings are compiled only in debug_assertions; release binary contains none of the env names or seeding path.
- Regression/verification: release build + strings scan (no test-credential names).
- Outstanding: independent reproduction of the original acceptance case.

### SEC-30 — Finish bootstrap with a proven durable sign-in path and explicit recovery readiness

- Priority: P1; Gemini: `REOPEN_INCOMPLETE`; Kimi: `ACCEPTED_VERIFIED`; current: **IMPLEMENTED_VERIFIED**.
- Correction: Bootstrap and durable sign-in path checks exclude retired contacts; tests cover retired-only installations and surviving methods. Scripted full browser journey remains part of SEC-32.
- Regression/verification: database::bootstrap_ignores_retired_contacts_as_durable_authentication.
- Outstanding: independent reproduction of the original acceptance case.

### SEC-31 — Provide safe retirement of an enrolled authentication contact

- Priority: P2; Gemini: `REOPEN_INCORRECT_FIX`; Kimi: `ACCEPTED_VERIFIED`; current: **IMPLEMENTED_VERIFIED**.
- Correction: Every auth_contact consumer filters retired rows; contact retirement, identity unlink and passkey revoke share one per-account advisory lock and transactional last-path invariant; sequential/concurrent tests.
- Regression/verification: database::retired_contacts_are_excluded_from_paths_admin_counts_and_bootstrap; concurrent_method_removal_cannot_remove_every_usable_path.
- Outstanding: independent reproduction of the original acceptance case.

### SEC-32 — Qualify every supported authentication method through the actual deployment

- Priority: P1; Gemini: `REOPEN_INCOMPLETE`; Kimi: `ACCEPTED_VERIFIED`; current: **PARTIALLY_QUALIFIED**.
- Correction: Controlled auth flows, magic link, passkey (virtual authenticator), device and session lifecycle are covered by API/browser suites; live Google OIDC and physical authenticators remain external.
- Regression/verification: controlled auth/browser suites; live Google/physical authenticator pending.
- Outstanding: Re-run the original acceptance case plus the new regression named in REGRESSION-TEST-MATRIX.md.

### SEC-33 — Qualify object ownership and protocol-specific authorization boundaries

- Priority: P1; Gemini: `REOPEN_INCORRECT_FIX`; Kimi: `ACCEPTED_VERIFIED`; current: **IMPLEMENTED_VERIFIED**.
- Correction: Cookie refresh now requires double-submit CSRF in addition to origin; Admin UI sends it; missing/wrong/valid cases and compat object-ownership tests.
- Regression/verification: api_v1::browser_refresh_rotates_the_cookie_without_exposing_a_bearer; object_ownership suite.
- Outstanding: independent reproduction of the original acceptance case.

### DATA-02 — Validate canonical Track identity and its relationship to exact-byte reuse

- Priority: P1; Gemini: `REOPEN_INCORRECT_FIX`; Kimi: `REOPEN_INCORRECT_FIX`; current: **IMPLEMENTED_VERIFIED**.
- Correction: Separated byte identity from semantic Track identity; exact-byte reuse requires matching title+primary Artist set; conflicts enter review; reviewed distinct Tracks share the verified object with independent listener state. Migration 0075; new ingest and database tests.
- Regression/verification: ingest::exact_bytes_with_conflicting_semantics_review_then_share_bytes_as_distinct_tracks; database::exact_bytes_can_back_distinct_reviewed_tracks_with_independent_state.
- Outstanding: independent reproduction of the original acceptance case.

### DATA-08 — Cancel timed-out work and prevent stale effects before retry

- Priority: P1; Gemini: `REOPEN_INCOMPLETE`; Kimi: `REOPEN_INCOMPLETE`; current: **IMPLEMENTED_VERIFIED**.
- Correction: Fenced exact-byte membership commits in-transaction; re-check fence before post-commit quality/genre/milestone effects; grace-window success is preserved. New stale-membership and grace-window tests.
- Regression/verification: ingest::membership_commit_is_fenced_inside_its_own_transaction; database::job_runtime_observes_cancellation_and_times_out_safely.
- Outstanding: independent reproduction of the original acceptance case.

### DATA-11 — Eliminate redundant ingestion probes, decodes and hashes safely

- Priority: P2; Gemini: `REOPEN_INCORRECT_FIX`; Kimi: `REOPEN_INCOMPLETE`; current: **IMPLEMENTED_VERIFIED**.
- Correction: Instrumented discovery, tag probe, media probe/decode, fingerprint, hash bytes, publication, reuse and conflict decisions; benchmark emits work counters; exact reuse verifies semantics before skipping decode.
- Regression/verification: WORK counters + ingest-benchmark emission; semantic reuse test.
- Outstanding: independent reproduction of the original acceptance case.

### DATA-12 — Repair job-event reconnect and stop terminal-event polling

- Priority: P2; Gemini: `REOPEN_REGRESSION`; Kimi: `REOPEN_INCORRECT_FIX`; current: **IMPLEMENTED_PENDING_QUALIFICATION**.
- Correction: SSE client now creates a fresh EventSource per attempt, handles terminal, cancels timers, ignores stale instances and stops polling after terminal. Unit tests pass; real-browser two-tab replay remains.
- Regression/verification: admin-ui transport.sse.test.ts (fresh source, terminal, cleanup).
- Outstanding: Re-run the original acceptance case plus the new regression named in REGRESSION-TEST-MATRIX.md.

### DATA-16 — Verify containment against object symlinks and inbound replacement races

- Priority: P2; Gemini: `REOPEN_INCORRECT_FIX`; Kimi: `REOPEN_INCORRECT_FIX`; current: **IMPLEMENTED_VERIFIED**.
- Correction: All media/artwork/passkey/probe reads use descriptor-relative no-follow handles; libc::O_NOFOLLOW; VerifiedSource walks parent components no-follow; object_path is debug-only. New stream containment and nested-symlink tests.
- Regression/verification: api_v1::stream_refuses_an_object_directory_replaced_by_a_symlink; source/storage symlink tests.
- Outstanding: independent reproduction of the original acceptance case.

### DATA-17 — Qualify storage and publication failure windows on supported filesystems

- Priority: P1; Gemini: `REOPEN_INCOMPLETE`; Kimi: `REOPEN_INCOMPLETE`; current: **PARTIALLY_QUALIFIED**.
- Correction: Local disk full/read-only/permission/interruption/mount-loss/symlink fault matrix passes. Representative NFS/NAS stale-handle and root-squash profiles remain unqualified (no authorized environment).
- Regression/verification: api/tests/storage.rs local fault matrix; NAS pending.
- Outstanding: Re-run the original acceptance case plus the new regression named in REGRESSION-TEST-MATRIX.md.

### DATA-25 — Bound whole-state export memory, transfer and consistency

- Priority: P2; Gemini: `REOPEN_INCOMPLETE`; Kimi: `REOPEN_INCOMPLETE`; current: **PARTIALLY_QUALIFIED**.
- Correction: Export now has a hard row bound and per-query LIMITs; cancellation/disconnect resource release and true streaming export remain unqualified.
- Regression/verification: export row bound (no cancellation/streaming qualification).
- Outstanding: Re-run the original acceptance case plus the new regression named in REGRESSION-TEST-MATRIX.md.

### DATA-27 — Benchmark representative libraries and total system resources comparably

- Priority: P1; Gemini: `REOPEN_INCOMPLETE`; Kimi: `REOPEN_INCOMPLETE`; current: **PARTIALLY_QUALIFIED**.
- Correction: Existing 40K/150K/550K synthetic staged benchmarks and resource capture retained; no new real-media or full cgroup/child-process run in this session.
- Regression/verification: existing synthetic benchmarks retained; not re-run.
- Outstanding: Re-run the original acceptance case plus the new regression named in REGRESSION-TEST-MATRIX.md.

### DATA-28 — Run sustained mixed-load and recovery qualification

- Priority: P1; Gemini: `REOPEN_INCOMPLETE`; Kimi: `REOPEN_INCOMPLETE`; current: **PARTIALLY_QUALIFIED**.
- Correction: Existing 6.8-minute composed run retained; the required 24-hour endurance run was not executed in this environment.
- Regression/verification: existing 6.8-minute run retained; 24h pending.
- Outstanding: Re-run the original acceptance case plus the new regression named in REGRESSION-TEST-MATRIX.md.

### PROD-05 — Provide native search continuation beyond its first result cap

- Priority: P1; Gemini: `REOPEN_INCOMPLETE`; Kimi: `ACCEPTED_VERIFIED`; current: **IMPLEMENTED_VERIFIED**.
- Correction: Search type/cursor/limit documented; CLI --type/--cursor added and nextCursors emitted; multi-page API test passes. Live packaged-CLI continuation remains part of PROD-18.
- Regression/verification: api_v1 search continuation tests + CLI --type/--cursor.
- Outstanding: independent reproduction of the original acceptance case.

### PROD-07 — Make the API contract accurate and restore contract-blocked Admin actions

- Priority: P1; Gemini: `REOPEN_INCOMPLETE`; Kimi: `REOPEN_REGRESSION`; current: **IMPLEMENTED_VERIFIED**.
- Correction: Restored device approval without clientId/scopes, optional prune bodies, legacy UUID Track cursors; made additive response fields optional; bumped contract 1.1.0 with compatibility note and regenerated consumers.
- Regression/verification: api_v1::legacy_10x_requests_remain_wire_compatible; published_contract_documents_search_and_session_shapes.
- Outstanding: independent reproduction of the original acceptance case.

### PROD-10 — Qualify accessibility of actual protected workflows and dialogs

- Priority: P2; Gemini: `REOPEN_INCOMPLETE`; Kimi: `REOPEN_INCOMPLETE`; current: **PARTIALLY_QUALIFIED**.
- Correction: Automated axe/focus/zoom/theme checks pass on the prior candidate; no human screen-reader/high-contrast session was executed.
- Regression/verification: prior automated a11y audit retained; human AT pending.
- Outstanding: Re-run the original acceptance case plus the new regression named in REGRESSION-TEST-MATRIX.md.

### PROD-13 — Publish and qualify an installable immutable candidate

- Priority: P1; Gemini: `REOPEN_INCOMPLETE`; Kimi: `REOPEN_INCOMPLETE`; current: **PARTIALLY_QUALIFIED**.
- Correction: Local immutable image identities and artifact-only install remain verified by prior evidence; published multi-arch digests and clean-host install are external.
- Regression/verification: local artifact identity evidence retained; publication pending.
- Outstanding: Re-run the original acceptance case plus the new regression named in REGRESSION-TEST-MATRIX.md.

### PROD-14 — Complete first-run storage registration, permissions and setup instructions

- Priority: P1; Gemini: `REOPEN_INCOMPLETE`; Kimi: `REOPEN_INCOMPLETE`; current: **IMPLEMENTED_VERIFIED**.
- Correction: A fresh disposable Compose topology was installed from the immutable local candidate images: migrations current, supported storage registration (idempotent, foreign-marker refusal), non-root permissions, provider propagation, readiness, 40/40 integrated checks, bootstrap and browser sign-in.
- Regression/verification: qualification.py prepare/firstrun PASS; see r3-composed/.
- Outstanding: NAS/root-squash remains an external profile.

### PROD-15 — Wire supported provider configuration through the distribution allowlist

- Priority: P2; Gemini: `REOPEN_INCOMPLETE`; Kimi: `REOPEN_INCOMPLETE`; current: **PARTIALLY_QUALIFIED**.
- Correction: Configuration allowlist/validation reaches the API and fails closed; live Telegram/SMTP/Google provider smokes remain external.
- Regression/verification: controlled config/provider fixtures; live providers pending.
- Outstanding: Re-run the original acceptance case plus the new regression named in REGRESSION-TEST-MATRIX.md.

### PROD-16 — Qualify secure CLI credential storage for the supported packaging/platforms

- Priority: P1; Gemini: `REOPEN_INCOMPLETE`; Kimi: `REOPEN_INCOMPLETE`; current: **IMPLEMENTED_VERIFIED**.
- Correction: Live systemd-creds round-trip and preflight pass on this Linux host; the packaged CLI container was verified to be automation-only and to fail before collecting interactive credentials when the secure backend is absent.
- Regression/verification: see PROD-CLI-QUALIFICATION.md and C3-LIVE-REPORT-1.1.0.json.
- Outstanding: independent live replay.

### PROD-18 — Qualify CLI commands against the actual API and packaged runtime

- Priority: P2; Gemini: `REOPEN_INCOMPLETE`; Kimi: `REOPEN_INCOMPLETE`; current: **IMPLEMENTED_VERIFIED**.
- Correction: The comprehensive 45-check live CLI harness passed against a clean exported committed source and real disposable API/database, covering auth, device, search continuation, catalog, playlists, listener state, export/import, MQL, admin, SSE, CA, expiry/revocation and contract failure. The packaged CLI container was also executed against a real API for status/contract/read/scope-denial and automation-only login behavior.
- Regression/verification: see PROD-CLI-QUALIFICATION.md and C3-LIVE-REPORT-1.1.0.json.
- Outstanding: independent live replay.

### PROD-19 — Provide coherent backup and prove restoration into a fresh installation

- Priority: P1; Gemini: `REOPEN_INCOMPLETE`; Kimi: `REOPEN_INCOMPLETE`; current: **PARTIALLY_QUALIFIED**.
- Correction: Disposable PostgreSQL+storage backup/restore round-trip passes locally; off-host encrypted retrieval and representative RTO/RPO remain external.
- Regression/verification: backup_restore_test.py PASS; off-host pending.
- Outstanding: Re-run the original acceptance case plus the new regression named in REGRESSION-TEST-MATRIX.md.

### PROD-24 — Record exact source contents and built artifact provenance

- Priority: P1; Gemini: `REOPEN_INCORRECT_FIX`; Kimi: `ACCEPTED_VERIFIED`; current: **IMPLEMENTED_VERIFIED**.
- Correction: candidate.py and provenance.py now share one .dockerignore-accurate component-relative hashing algorithm; equality and tamper tests pass.
- Regression/verification: tests/test_provenance_identity.py.
- Outstanding: independent reproduction of the original acceptance case.

### PROD-31 — Provide useful credential-safe logs at the edge and API

- Priority: P2; Gemini: `REOPEN_INCOMPLETE`; Kimi: `ACCEPTED_VERIFIED`; current: **IMPLEMENTED_VERIFIED**.
- Correction: API access log includes the edge/API request id; MELODEE_DEBUG_ADMIN stderr diagnostics removed; edge correlation/redaction test passes via real nginx.
- Regression/verification: real nginx request-id correlation; debug diagnostic scan.
- Outstanding: independent reproduction of the original acceptance case.

### PROD-33 — Reconcile stale documentation and repair concrete formatting errors

- Priority: P2; Gemini: `ACCEPTED_VERIFIED`; Kimi: `REOPEN_INCOMPLETE`; current: **IMPLEMENTED_VERIFIED**.
- Correction: API docs, component docs, contract pins, generated website component imports and the API reference were regenerated; Docusaurus production build and output verification pass. Stale 1.0.1 claims in current docs were reconciled; historical evidence remains labeled historical.
- Regression/verification: see STATUS/website build evidence.
- Outstanding: independent documentation review.

### PROD-34 — Make release, completion and change claims accurately describe qualification

- Priority: P2; Gemini: `REOPEN_INCOMPLETE`; Kimi: `ACCEPTED_VERIFIED`; current: **IMPLEMENTED_VERIFIED**.
- Correction: design/STATUS.md now describes the uncommitted corrective working tree, its exact source identity, corrective scope, executed gates and remaining qualification without claiming clean/committed/release-ready state.
- Regression/verification: see STATUS/website build evidence.
- Outstanding: independent documentation review.

## Additional findings

### NEW-01 — Inconsistent artifact source hashing

- Current: **IMPLEMENTED_VERIFIED**.
- Correction: Unified source hashing (PROD-24); candidate/provenance agreement and tamper tests.
- Evidence: Reproduce the original NEW-01 observation against the current source; see PROD-24.

### NEW-02 — Unversioned and undocumented API changes

- Current: **IMPLEMENTED_VERIFIED**.
- Correction: Unversioned wire changes addressed by compatibility restoration + 1.1.0 contract bump, regenerated consumers and structural tests.
- Evidence: Reproduce the original NEW-02 observation against the current source; see PROD-05/PROD-07/SEC-06.

### NEW-03 — Duplicate authentication-email telemetry

- Current: **IMPLEMENTED_VERIFIED**.
- Correction: Single mail instrumentation ownership; main.rs no longer double-wraps; structural regression test.
- Evidence: Reproduce the original NEW-03 observation against the current source; see SEC-28.

### NEW-04 — Production administrative debug logging

- Current: **IMPLEMENTED_VERIFIED**.
- Correction: Production MELODEE_DEBUG_ADMIN eprintln diagnostics removed.
- Evidence: Reproduce the original NEW-04 observation against the current source; see SEC-25/PROD-31.

### NEW-05 — HSTS inheritance regression

- Current: **IMPLEMENTED_VERIFIED**.
- Correction: HSTS inheritance corrected and verified with real nginx.
- Evidence: Reproduce the original NEW-05 observation against the current source; see SEC-10.

### NEW-06 — Contradictory status documentation

- Current: **IMPLEMENTED_VERIFIED**.
- Correction: The current STATUS section was rewritten to match the dirty, uncommitted working tree; stale clean/committed/upgrade/PROD-36 claims were replaced and historical sections explicitly labeled historical.
- Evidence: `design/STATUS.md`; Docusaurus build and output verification pass.

### NEW-07 — Incorrect ARM64 O_NOFOLLOW constant

- Current: **IMPLEMENTED_VERIFIED**.
- Correction: Hardcoded O_NOFOLLOW replaced with libc constant; source parent walk protects both architectures; ARM64 runtime remains a qualification note.
- Evidence: Reproduce the original NEW-07 observation against the current source; see DATA-16.

## Previously accepted actions

The 62 actions accepted by both reviewers were revalidated by the complete component gates and adjacent regression suites: API 35/35, Admin UI gate PASS, Auth UI gate PASS, CLI 17/17, root distribution 47/47 and real-nginx edge 9/9. No accepted action was intentionally changed to a less strict behavior; restrictions added by SEC-03/05/18/20 intentionally narrow automation authority and are recorded as corrective scope.

One accepted behavior changed in a way reviewers should re-check: a sole passkey is now refused by `passkey::revoke` (last-usable-path invariant), and account/storage/mail diagnostics are no longer reachable by automation tokens. These follow SEC-31/SEC-03/SEC-05 rather than the prior accepted behavior.
