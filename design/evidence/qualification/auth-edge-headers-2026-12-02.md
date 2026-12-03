# Authentication edge security headers — runtime evidence 2026-12-02

Requests were made through the composed HTTPS edge of the isolated candidate
(`audit-final-1`, nginx 1.29.2): `GET /auth/login` (200), a real static 404
(`GET /assets/missing.js`), and the Auth UI SPA fallback.

Both the 200 and the real 404 carry the reviewed policy:

- `Content-Security-Policy` with `default-src 'self'`, restricted Google GIS
  origins, `object-src 'none'`, `base-uri 'none'`, `frame-ancestors 'none'`,
  `form-action 'self'`
- `Cross-Origin-Opener-Policy: same-origin-allow-popups`
- `Cross-Origin-Resource-Policy: same-origin`
- `Referrer-Policy: no-referrer`
- `Permissions-Policy: camera=(), microphone=(), geolocation=(), payment=(), usb=()`
- `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`,
  `X-Permitted-Cross-Domain-Policies: none`

`scripts/do-static-extras.py` additionally enforces template parity and renders
both Auth listeners; on a host without nginx it reports the check as NOT RUN
rather than passing it.
