# Remaining limitations

This pass corrects the two owner-testing blockers. It does not make the branch
merge-ready, release-ready or independently re-accepted, and it does not close the
other release qualifications.

## Residual engineering limits in this corrective scope

1. **Conflict-approval workflow.** The documented policy is now executable through
   the public API by resolving the `ingest.identity_conflict` review and retrying
   the originating succeeded ingest job. This is a deliberately narrow condition
   (ingest kind, succeeded state, resolved conflict review on the same operation).
   A richer decision taxonomy (`accept-distinct` vs `correct-metadata`) or an
   automatic re-run trigger remains an owner/architecture decision.
2. **User-state import item granularity.** Import batches verify job ownership at
   the plan lock, before each item and at the fenced plan finalisation. An epoch
   replacement interleaved inside a single multi-statement item can still leave
   that one item applied. It is bounded to one idempotent user-state item and
   never affects catalog identity, memberships or media.
3. **Retention cleanup.** `CleanupHandler` deletes already-expired authentication
   and operational bookkeeping rows. Those deletes are bounded, idempotent
   retention operations rather than catalog/listener effects and are not
   individually transaction-fenced; a stale cleanup can still prune rows that were
   already due for expiry.
4. **Nontransactional move recovery.** If a move loses ownership after copying the
   target object but before the fenced location switch, the copied object remains
   as a deterministic unreferenced object. It is not catalog-visible, is reusable
   and is reclaimable; the code never deletes a possibly shared path.
5. **Normalize compensation.** A rename performed by a stale attempt is removed
   only when this attempt created the output path; a pre-existing output is never
   deleted.
6. **Fingerprint auxiliary objects.** A stale attempt that loses ownership after
   publishing the auxiliary fingerprint payload but before the fenced evidence row
   leaves a deterministic unreferenced auxiliary object. It is not catalog-visible
   and is reusable; the evidence row is refused.
7. **Platform.** Execution and qualification were x86_64 only. ARM64 was not
   executed; the descriptor-flag source correction remains platform-qualified.

## Explicitly outstanding qualifications

- **SEC-07:** delayed/lost cross-app refresh can still force reauthentication; the
  lost-response replay defense is intact but product recovery is not fixed here.
- **PROD-07 / NEW-02:** `AutomationScope` values rejected by the real baseline
  Auth UI validator; the compatibility claim is unchanged.
- **DATA-25:** large-state import remains capped (20,000 items) with per-item
  resolution; no segmented large import workflow.
- **DATA-27/DATA-28/DATA-17:** representative real-media capacity, the nine
  independent mixed-probe statistics failures, 24-hour endurance, and NAS/NFS
  profiles remain unqualified.
- **PROD-13/PROD-14/PROD-19:** published multi-architecture digests, clean-host
  artifact-only install, off-host protected recovery and representative RTO/RPO.
- **SEC-32/PROD-15/PROD-10:** live Google OIDC/physical WebAuthn, live provider
  smokes, and human assistive-technology/high-contrast qualification.
- **SEC-03:** the conservative interactive-only account/storage/diagnostics policy
  still requires an explicit owner decision.

## Verification limits

The API gate and composed rehearsal are local automated evidence. They do not
prove a real corpus, NAS/mount semantics, external providers or clients,
production restore, hosted CI or sustained scale. The owner-testing rehearsal
uses generated media and disposable services only.
