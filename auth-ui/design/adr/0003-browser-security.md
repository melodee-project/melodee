# ADR 0003 — Deliberate email confirmation and reviewed device consent

**State:** accepted implementation for API 1.0.0; upstream security invariants remain authoritative.

Opening a magic link never consumes it; deliberate confirmation triggers the one-time operation. Remove sensitive URL promptly, hold only ephemeral memory as necessary, no persistent browser bearer. API HttpOnly session, CSRF and origin checks are authoritative. Device consent binds to exact reviewed code/account/client/scopes/expiry; reset on any change, reject stale asynchronous responses, no automatic approval. The server must enforce grant identity, recency, expiry and atomic consumption; UI cannot fix an upstream authorization race. Logout/decision network errors are not success. Trade-off: an extra click and re-review protect accidental or mismatched approval. Test scanner-like loading, editing after consent, racing lookups and explicit denial. No analytics or external content in auth routes.
