# Roadmap

| Order | Scope | Status | Evidence / dependency |
|---|---|---|---|
| 1 | A0–A3 foundation, browser sign-in, device grant and real vertical proof | COMPLETE (disposable live) | Contract 1.0.0; device proof with deterministic native client; CLI joint test pending its 1.0.0 adoption |
| 2 | A4 passkeys | COMPLETE (virtual authenticator) | Discoverable sign-in, labels, step-up, last-path; hardware/synced/recovery qualification external |
| 3 | A5 Google | COMPLETE (controlled provider) | Browser sign-in, nonce/ID-token linking, conflict policy; live Google external |
| 4 | A6–A8 account security, automation/compatibility, recovery/bootstrap | COMPLETE (disposable live) | Contacts, sessions, credentials, recovery, operator bootstrap; provider-outage rehearsal external |
| 5 | A9 ecosystem integration | PARTIAL | Auth UI boundaries documented and device grant proven; CLI/Admin/Android/MeloAmp owners must adopt 1.7.0 and run joint tests |
| 6 | A10 production readiness | IMPLEMENTED; EXTERNAL REVIEW PENDING | OCI/static packaging, headers, HTTPS proxy, docs, versioning, license review, container check, internal security review; independent review and owner approval outstanding |

The application is `2026.12.0` (`initial-release`, `not-published`), not a
published release. A passing disposable suite is not a production qualification and does
not replace independent review, live-provider/hardware testing or real-client
qualification.

## Dependency-ordered remaining work

1. Owner commissions the independent security review; findings are closed or
   explicitly accepted.
2. Owner/operations qualify live Google, physical/synchronized passkeys,
   protected-object restore and provider/SMTP outages.
3. CLI, Admin UI, Android and MeloAmp owners adopt API 1.7.0 and run the joint
   ecosystem matrix.
4. Owner authorizes any release, tag, publication or deployment.

Do not add an Auth UI-owned identity service, open registration, token broker,
cross-origin credentialed fallback or client-side authorization to bypass any
external dependency.
