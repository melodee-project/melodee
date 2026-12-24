---
title: "Session refresh"
sidebar_label: "Session refresh"
slug: "/melodee-api/session-refresh/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-api" data-source-path="api">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/api">melodee-project/melodee</a> under <code>api/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>1.19.0</code>. License MIT. Status: distribution 1.19.0 candidate; container image published to GHCR with a registry-confirmed pinned digest; not independently production-qualified or security-reviewed. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

Access credentials are valid for 15 minutes. Use `POST /api/v1/auth/refresh`
before expiry, or immediately after a `401` caused by access expiry, to obtain a
replacement. The request is unauthenticated at the HTTP middleware layer because
the refresh credential is the authentication proof.

```http
POST /api/v1/auth/refresh
Content-Type: application/json

{"refreshToken":"<current-or-expired-access-credential>"}
```

Successful response:

```json
{"accessToken":"...","tokenType":"Bearer",
 "expiresAtMillis":1790000000000,
 "sessionExpiresAtMillis":1797000000000}
```

The previous credential is consumed. A second use returns `401` and revokes the
session family. Browser clients also receive a replacement HttpOnly session
cookie and CSRF cookie.

Client rules:

- keep one refresh operation in flight (single-flight);
- store the credential in OS-backed secure storage on mobile/desktop;
- do not put credentials in URLs or logs;
- on `401`, refresh once, then retry the original request once;
- after a replay error, discard the credential and re-authenticate;
- bounded retry/backoff only; never loop refresh forever;
- a 401 with a network-ambiguous outcome must be treated as possibly consumed:
  re-read secure storage, do not repeatedly replay the old value.

Automation credentials retain their separate 30-day explicit lifecycle and are
not eligible for this endpoint. Device authorization remains its own flow.
