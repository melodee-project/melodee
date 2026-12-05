# 0005 — Passkey browser boundary

**Status:** accepted local implementation consequence of upstream ADR 0004/0009
for API `1.0.0`. Supersedes the development-era blocked-sign-in decision.

## Context

API `1.0.0` implements the cookie-only browser boundary for passkeys:

* `POST /api/v1/auth/passkeys/sign-in/finish` sets HttpOnly session and CSRF
  cookies for browser requests and returns no reusable bearer;
* the passkey list publishes labels, creation/last-used timestamps, counter,
  transports and backup state, without protected-object or raw credential IDs;
* `PUT /api/v1/auth/passkeys/{id}` edits a label;
* `POST /api/v1/auth/passkeys/step-up/start|finish` provides a genuine
  recent-authentication step-up and refreshes session freshness;
* capability discovery reports WebAuthn RP configuration and whether protected
  storage is writable;
* the one-time sign-in flow cookie is cleared after use.

## Decision

1. The Auth UI owns presentation, native WebAuthn calls and base64url conversion
   only. All challenges, origin/RP checks, signatures, counters, protected-object
   storage and session issuance remain in `melodee-api`.
2. Discoverable passkey sign-in is implemented and receives only HttpOnly
   cookies. The UI never reads or persists a bearer.
3. Enrollment, listing, label editing, revocation and step-up use the interactive
   cookie session and the API's recent-auth policy. Success is shown only after
   API confirmation.
4. A `403 reauthentication_required` opens an explicit step-up dialog. A passkey
   assertion refreshes the current session; email reauthentication remains the
   fallback. Nothing is auto-approved.
5. The UI does not render protected-object IDs, raw credential IDs, user handles
   or challenge bytes. It does not invent labels or timestamps.
6. When `protectedStorageWritable` is false, enrollment is disabled with an
   operator-prerequisite message. Existing passkeys may still sign in.
7. The API's last-usable-path guard is surfaced, never bypassed.
8. Virtual-authenticator verification is labeled separately from physical,
   synced-provider, hardware recovery and restore qualification.

## Consequences

* AC-31/32/33 are implemented and live-verified with Chromium's virtual
  authenticator.
* AC-34 (physical/synced authenticators and protected-object recovery) remains an
  external qualification.
* Any future API change to passkey cookies, metadata, labels or step-up must be
  reflected in the contract pin, runtime validators and integration harness.
