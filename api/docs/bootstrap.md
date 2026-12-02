# Bootstrap a fresh installation

`melodee-api bootstrap` provisions the first administrator of an empty
installation. It is a **local operator command**, not an HTTP onboarding flow:
it needs the configured database and prints a one-time challenge to the console.

## Prerequisites

1. PostgreSQL 15+ reachable through `MELODEE_DATABASE_URL`.
2. At least one Storage Volume directory initialised and registered, and
   `MELODEE_PUBLIC_BASE_URL` set to the URL browsers use (for example
   `https://music.example.test`).
3. For browser sign-in after bootstrap, `MELODEE_WEBAUTHN_RP_ID` and
   `MELODEE_WEBAUTHN_ORIGIN` (passkeys) or SMTP settings (magic links).

The command applies pending forward migrations itself, so it is safe on a brand
new database and refuses to continue if an applied migration's text changed.

## Run it

```bash
MELODEE_DATABASE_URL='postgres://melodee@db/melodee' MELODEE_PUBLIC_BASE_URL='https://music.example.test' \
  ./melodee-api bootstrap --name "Ada Administrator"

melodee-api bootstrap: installation initialized
Administrator account: 01a2…-…
Challenge valid for 30 minutes; it is shown once and stored only as a digest.

Complete it in the Auth UI (browser session cookie):
  POST https://music.example.test/api/v1/auth/bootstrap
  Content-Type: application/json
  {"code":"<64 hex characters>"}

Native client (bearer session):
  curl -sS -X POST https://music.example.test/api/v1/auth/bootstrap \
    -H 'content-type: application/json' --data '{"code":"<64 hex characters>"}'

Then, with that session, enroll a passkey or verify a contact address so the
installation has a real sign-in path. Do not paste this challenge into logs.
```

The challenge is 256 bits of entropy; PostgreSQL stores only its SHA-256 digest.
Exactly one request can consume it. `POST /api/v1/auth/bootstrap` returns the same
browser/native session shapes as every other sign-in (see
[Browser and native sessions](browser-sessions.md)); in a browser the response is
an `HttpOnly` cookie and the JSON body contains no token.

## After the challenge

The new session has every administrative capability (`admin_jobs`,
`admin_catalog`, `admin_storage`, `admin_providers`, `admin_reports`,
`admin_accounts`). Immediately establish a durable, verified sign-in path:

1. **Passkey** — `POST /api/v1/auth/passkeys/register/start` then
   `/register/finish` (requires a writable Storage Volume for the protected
   public-key object).
2. **Verified contact + magic link** — `POST /api/v1/auth/contacts`, deliver the
   verification token through the configured SMTP relay, then
   `POST /api/v1/auth/contacts/verify`. Only verified contacts can request magic
   links.
3. **Google** — link an identity from the authenticated session
   (`POST /api/v1/auth/google/nonce`, then `/auth/google/link`).

Keep the printed challenge out of shell history, tickets, chat and CI logs.

## Interrupted bootstrap and re-initialisation guards

| Situation | Behaviour |
|---|---|
| Command interrupted before completing | Re-run with the same `--name`; a new challenge replaces the old one (`resumed` is reported) and the previous code stops working. |
| Challenge expired | Re-run the command; a fresh challenge is issued. |
| Installation completed but the session was lost before any sign-in path was enrolled | `melodee-api bootstrap --name "…" --reset` re-opens it, because no verified contact, passkey or linked identity exists yet. |
| Installation completed **and** has a verified sign-in path | `--reset` is refused; use the normal recovery flow. The HTTP endpoint returns `409 bootstrap_complete`. |
| Attacker without local database access | Cannot bootstrap: issuing a challenge requires the local command; the endpoint only consumes a secret the operator already has. |
| Attacker with local database access | Already root-equivalent on this host; treat host access as administrative. |

Resetting a completed installation never deletes accounts, sessions, contacts or
passkeys; it only issues a new one-time challenge for the same first
administrator account.

## Recovery when no sign-in path exists

If the administrator account is lost entirely (for example the only passkey was
destroyed and no contact is verified), there is deliberately no HTTP bypass.
Use an operator-run account recovery: verify that no usable path remains, then
run `--reset` if the installation is still pending/complete-without-paths, or
restore from backup. Document the action in the operations log.

## Verification evidence

`tests/api_v1.rs` covers provisioning, one-time completion, replay rejection,
resume-after-interrupt, refusal once a verified contact exists, and completion
through the HTTP endpoint. This is automated verification only; the operator
procedure itself has not been exercised on production-like infrastructure.
