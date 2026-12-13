# Deploying the Melodee Auth UI

The Auth UI is a static browser application served by an HTTPS reverse proxy on
the same origin as the Melodee API. It is not an identity server: the API owns
cookies, CSRF/origin policy, identity, grants, capabilities and access control.

The current image is the `2026.12.0` initial release (`not-published`), supported
API contract `>=1.0.0 <2.0.0` with a `1.7.0` vendored baseline. It is not
deployed or approved for production.

## Required configuration

1. Build the OCI image from the committed lockfile:

   ```sh
   docker build \
     --build-arg APP_VERSION="$(cat VERSION)" \
     --build-arg SOURCE_REVISION="$(git rev-parse HEAD)" \
     --build-arg API_CONTRACT=">=1.0.0 <2.0.0" \
     --build-arg VITE_GOOGLE_CLIENT_ID="$MELODEE_GOOGLE_CLIENT_ID" \
     -t melodee-auth-ui:2026.12.0 .
   ```

   `VITE_GOOGLE_CLIENT_ID` is a public Google OAuth client ID, not a secret.
   Omit it to disable browser Google identity linking; Google browser sign-in
   still works when the API is configured.

2. Provide a certificate and key for the public hostname at
   `/etc/nginx/tls/server.crt` and `/etc/nginx/tls/server.key` (read-only mount).
   The certificate must be valid for the public hostname and trusted by clients.
   There is no HTTP listener and no self-signed production fallback.

3. Set `MELODEE_API_UPSTREAM` to the API's HTTP listener reachable from the
   container, for example `melodee-api:8080`. The reverse proxy is the only
   public listener. `MELODEE_UI_PORT` defaults to `8443` and changes the
   container's HTTPS listener; publish that port.

4. Configure the API:

   ```sh
   MELODEE_PUBLIC_BASE_URL=https://auth.example.test
   MELODEE_WEBAUTHN_RP_ID=example.test
   MELODEE_WEBAUTHN_ORIGIN=https://auth.example.test
   # optional Google browser sign-in and linking
   MELODEE_GOOGLE_CLIENT_ID=...
   MELODEE_GOOGLE_CLIENT_SECRET=...
   MELODEE_GOOGLE_REDIRECT_URI=https://auth.example.test/api/v1/auth/google/sign-in/callback
   MELODEE_AUTH_BROWSER_RETURN_URL=https://auth.example.test/auth/account?google=signedin
   ```

   `MELODEE_PUBLIC_BASE_URL` must match the browser origin byte-for-byte
   (`scheme://host[:port]`). It is the same-origin CSRF check, the device
   verification-link base and the cookie `Secure` decision. Production must use
   `https://`. A writable API storage volume is required for passkey enrollment.

5. Run the container:

   ```sh
   docker run --rm --name melodee-auth-ui \
     -p 8443:8443 \
     -e MELODEE_API_UPSTREAM=host.docker.internal:8080 \
     -v /etc/melodee/tls/server.crt:/etc/nginx/tls/server.crt:ro \
     -v /etc/melodee/tls/server.key:/etc/nginx/tls/server.key:ro \
     melodee-auth-ui:2026.12.0
   ```

   In Compose, the API and UI share a network and `MELODEE_API_UPSTREAM` names
   the API service. Do not publish the API directly to the internet without the
   same-origin proxy and API TLS policy.

## What the shipped proxy does

* `/api/` is proxied before any SPA fallback. Unknown API paths remain API
  responses (JSON or empty 404), never HTML.
* `/rest`, `/System`, `/Users`, `/Items`, `/Audio`, `/Sessions` and `/Playlists`
  are proxied to the API's compatibility adapters.
* `/healthz` is proxied for liveness.
* `/auth/` and `/index.html` are served with `Cache-Control: no-store` and never
  externally cached.
* Hashed `/assets/` are immutable for one year.
* Every response carries CSP (including `frame-ancestors 'none'`), `nosniff`,
  `no-referrer`, `X-Frame-Options: DENY`, a narrow Permissions Policy and
  cross-origin headers. These are actual HTTP headers, not a host-specific
  `_headers` file or a CSP `<meta>` that cannot enforce `frame-ancestors`.
* Access logs use `$uri`, not `$request_uri`, so magic-link tokens, recovery
  tokens, device codes, query strings and referrers are not written. Do not
  enable an alternative log format that records query strings.
* The container runs the static bundle on nginx; there is no Node.js runtime and
  no runtime API base URL compiled into the bundle. Browser requests use
  relative `/api/v1/...` paths on this same origin.

## CSP notes

Mantine requires `style-src 'unsafe-inline'`. Scripts remain `'self'`. The
explicit Google identity-link action additionally allows the documented Google
Identity Services origins for script/frame/connect and Google image/font hosts.
No analytics, arbitrary CDNs or external fonts are allowed.
`Cross-Origin-Opener-Policy` is `same-origin-allow-popups` so the Google prompt
can keep a restricted opener; cross-origin popups cannot read this document.

## Version and license metadata

The image carries OCI labels for title, version, revision, license, source,
supported API contract and release status. `/version.json` is emitted by the
build and reports the same application version, release status, contract range
and source revision. The UI footer shows the application version and supported
API range.

The application source is MIT. The vendored upstream OpenAPI artifact is
proprietary per its own metadata; confirm redistribution terms before publishing
a package that includes it.

## Verification

```sh
bash scripts/verify-container.sh
curl --cacert ./test-ca.pem -sSD - https://auth.example.test/auth/login -o /dev/null
curl --cacert ./test-ca.pem -sSD - https://auth.example.test/api/v1/openapi.json -o /dev/null
curl --cacert ./test-ca.pem -sSD - https://auth.example.test/api/v1/does-not-exist
curl --cacert ./test-ca.pem -sS  https://auth.example.test/version.json
```

Check for `Cache-Control: no-store` on auth/API responses, the CSP and
`frame-ancestors` header, non-HTML API errors, version metadata and absence of
secrets in nginx access/error logs. The disposable integration harness automates
these checks; a passing build alone is not deployment qualification.

HSTS is intentionally left to the operator's site-wide proxy policy because the
same image is used with disposable loopback test certificates. Add
`Strict-Transport-Security` only after the public hostname and TLS renewal plan
are settled.

## Upgrade and rollback

The UI is stateless. Replace the image digest to upgrade; start the previous
digest to roll back. Check the new image's declared API contract against the API
in service before either action, and back up the API database and
protected-object volume. See [release and upgrade](../docs/release-and-upgrade.md).
