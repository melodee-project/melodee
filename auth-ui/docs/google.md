# Google authentication

Google is optional and capability-driven. The API owns provider configuration,
ID-token verification, identity lookup, linking policy and account state.

## Sign-in

Browser Google sign-in uses the API authorization-code flow:

1. The UI links to `/api/v1/auth/google/sign-in/start` on the same origin.
2. The API sets a short-lived HttpOnly flow cookie and redirects to Google.
3. Google returns to `/api/v1/auth/google/sign-in/callback`.
4. The API verifies state, PKCE, issuer, audience, signature, expiry and nonce,
   finds the **already-linked** identity, and sets HttpOnly session cookies.
5. The API redirects to `MELODEE_AUTH_BROWSER_RETURN_URL` on the same origin.

An unlinked Google identity never creates an account. A matching email is not an
account key. Provider cancellation currently lands on the API callback JSON; the
UI shows cancellation at the provider but cannot intercept the cross-origin
return.

## Linking

The API's browser link flow and sign-in flow share one redirect URI, and the link
callback returns JSON. To keep linking inside the UI, the app uses the documented
nonce + ID-token path:

1. `POST /api/v1/auth/google/nonce` returns an account-bound one-time nonce
   (requires recent auth).
2. The public Google Identity Services script obtains an ID token containing that
   nonce.
3. `POST /api/v1/auth/google/link` verifies the token and links the identity.

The UI loads the GIS script only on an explicit **Link a Google identity**
action. It uses `ux_mode: "popup"` and exposes a cancel action. A conflict
(`409 identity_conflict`) is shown as "already linked to another account"; no
email merge occurs.

## Configuration

API:

```sh
MELODEE_GOOGLE_CLIENT_ID=...
MELODEE_GOOGLE_CLIENT_SECRET=...
MELODEE_GOOGLE_ISSUER=https://accounts.google.com
MELODEE_GOOGLE_JWKS_URL=https://www.googleapis.com/oauth2/v3/certs
MELODEE_GOOGLE_REDIRECT_URI=https://auth.example.test/api/v1/auth/google/sign-in/callback
MELODEE_AUTH_BROWSER_RETURN_URL=https://auth.example.test/auth/account?google=signedin
```

UI build:

```sh
--build-arg VITE_GOOGLE_CLIENT_ID=$MELODEE_GOOGLE_CLIENT_ID
```

The client ID is public; never put the client secret in the UI build, bundle,
URL or repository.

## CSP and privacy

The Content-Security-Policy allows only the documented Google Identity Services
origins for script/frame/connect, plus Google image/font hosts where GIS requires
them. No broader third-party origin is allowed, and auth pages otherwise load no
external content. `Cross-Origin-Opener-Policy` is
`same-origin-allow-popups` so the GIS prompt can keep its restricted opener.

## Qualification boundary

Automated evidence uses a controlled OpenID Connect fixture (authorization code,
PKCE, JWKS, RS256 ID token, nonce) and a controlled GIS script injection. **Live
Google is not qualified**: real client configuration, consent screens, provider
outage behavior and Google policy changes remain external.
