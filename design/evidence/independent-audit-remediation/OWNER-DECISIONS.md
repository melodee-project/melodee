# Owner decisions

No owner decision was fabricated. The following are the genuine decisions or
ratifications still relevant to the corrected implementation.

1. **Canonical byte-sharing model (DATA-02).** The implemented model keeps the
   conservative review gate: unreviewed exact-byte conflicts go to
   `ingest.identity_conflict`, and an operator resolving the review authorizes a
   distinct Track that references the same verified object. If the owner wants an
   automatic distinct-Track rule or a richer review decision taxonomy (for
   example `accept-distinct` versus `correct-metadata`), that is an
   owner/architecture decision. The current behavior is fail-closed and does not
   silently merge.
2. **Account/storage automation delegation (SEC-03).** The implementation
   classifies account, storage and authentication-diagnostics administration as
   interactive-only because the existing scope vocabulary has no
   `accounts.*`/`storage.*` scopes. Adding such scopes would expand the published
   `AutomationScope` enum and API surface; that is an owner/contract decision. The
   conservative restriction is recorded here.
3. **Streaming whole-state export (DATA-25).** The corrective pass bounds export
   rows but does not redesign the export response into a stream. If true streaming
   is a release requirement, the owner should approve the wire-shape change
   (document/payload streaming) and the associated compatibility policy.
4. **NAS support scope (DATA-17/DATA-27/DATA-28).** The owner must either provide
   an authorized representative NAS/real-media environment for qualification or
   formally exclude NAS profiles and real-media capacity claims from the release.
5. **Release publication (PROD-13).** Publishing images, populating official
   release locks and creating tags/releases remain owner actions. This session
   performed none of them.

GitHub Private Vulnerability Reporting is no longer an owner blocker: it was
independently verified enabled with `gh api` on 2026-12-02.
