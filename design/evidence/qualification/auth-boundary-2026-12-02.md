# Authentication boundary and session journeys — real browser 2026-12-02

Stack: isolated candidate `audit-final-1` (dev-topology images built from the
clean tree at `d3feca6`, disposable PostgreSQL/library/Mailpit, HTTPS edge on
18443). Synthetic identities and a virtual authenticator only; no owner data,
NAS or production credentials were used.

Command (paced below the composed edge's deliberate 120 req/min anonymous-auth
limit rather than weakening it):

```bash
MELODEE_DEV_PROJECT=melodee-qual-inal-1 \
MELODEE_DEV_ENV_FILE=dev/qualification/audit-final-1/stack.env \
DEV_ORIGIN=https://audit-final-1.localhost:18443 \
DEV_MAILPIT=http://127.0.0.1:18025 \
DEV_CERT_SPKI=<pinned-dev-cert-spki> \
DEV_EVIDENCE_DIR=dev/qualification/audit-final-1/evidence/auth-boundary4 \
DEV_AUTH_PACING_MS=700 node scripts/dev_auth_boundary.mjs
```

Result: `100/100 checks passed`.

Covered: anonymous protected-route sweep and continuation sanitisation; magic-link
sign-in with intended route/query restoration; administration data reads only
after authorization; authorized reloads; loading/revoked/API-unavailable states
without a shell; retry recovery; virtual-authenticator passkey enrollment and
sign-in; session revocation; authenticated non-administrator access denial with
no administration reads and every authorization probe denied; pending-installation
setup redirect; disposal of the synthetic passkey and account.

Known limits: virtual authenticator rather than a physical security key; one
Chromium engine; the edge is a disposable local topology. Off-host/production
network conditions remain external qualification.

## Clean assembled candidate (audit-final-2)

Rerun against the clean candidate built from `ff09561` (immutable snapshots,
`releaseCandidate=true`, not published): **100/100 checks passed**.
