# ADR 0011 — Session refresh for long-lived playback

**Status:** Accepted for implementation; independent security review pending.
**Refines:** [ADR 0009](0009-browser-session-boundary.md) (browser session boundary).

> Numbering note: this record was originally filed as a second "ADR 0008",
> colliding with [ADR 0008 — Statistics and reporting](0008-reporting-by-design.md).
> It is renumbered 0011. References to "ADR 0008" in pre-renumbering evidence
> snapshots that concern session refresh mean this record.

## Decision

Keep one opaque session credential per interactive session family. The same
credential has two validity windows:

- **access window:** 15 minutes (`auth_session.rotate_at`); normal API and stream
  requests reject it after this point;
- **refresh window:** 90 days (family `absolute_expiry`); `POST /auth/refresh`
  accepts it until then and atomically rotates it.

The replacement credential is returned once in the response and set as the
HttpOnly session cookie. The consumed credential becomes replay evidence.

## Rationale

The existing durable session engine already stores only SHA-256 digests, uses
session families as the revocation unit and serializes concurrent rotation on the
session row. Reusing it avoids a second credential store or service, and keeps
browser cookie/CSRF behavior intact. A separate refresh token would duplicate the
same lifecycle without adding a security property that the family/rotation model
does not already provide.

## Security properties

- 256-bit random credential; only the digest is stored.
- Rotation is transactional and one concurrent request wins.
- Presenting a consumed credential revokes the family (`ReplayDetected`).
- Refresh checks current account status; disabled accounts cannot refresh.
- Refreshed requests still evaluate current account capabilities and scopes.
- Access-token revocation is immediate for new requests because every request
  re-reads session/family state. An already-open ranged response is not
  retroactively truncated.
- Access lifetime is not extended by rotation; the family absolute expiry is
  preserved.

## Explicit limitations

- Inactivity limit is the access window plus client refresh behavior; a separate
  30-day idle timer is **not** implemented.
- The credential is both access and refresh material, so a client must treat its
  stored value with refresh-token care.
- No OAuth/OIDC compliance claim is made.
- Clients must serialize refresh (single-flight); two concurrent refreshes revoke
  the family by replay detection as a deliberate fail-safe.
- Physical Android Auto/MeloAmp qualification remains external.

## Configuration

Constants live in `src/auth/mod.rs`:
`DEFAULT_SESSION_ROTATION_MS = 15 min`,
`DEFAULT_SESSION_ABSOLUTE_MS = 90 days`. Browser cookie expiry uses the absolute
window; bearer authentication uses the access window.
