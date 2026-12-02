# Authentication and security

Design baseline 0.2.0 · 2026-11-29 · America/Chicago


Reporting integration (0.2.0): Authorize quality details, diagnostics, individual listening reports, aggregate/community charts and exports independently of authentication success. Ordinary listeners see authorized personal state; cross-user reports require explicit permission. Aggregate disclosure can identify individuals in small installations; do not assume anonymity. Never emit credentials or private high-cardinality labels into metrics/logs. See [Statistics and reporting](10-statistics-and-reporting.md).

## 1. Direction and scope

Melodee owns the authentication experience and account lifecycle. A native `melodee-auth` Rust crate runs inside `melodee-api`; a separate `melodee-auth-ui` provides sign-in and account management. Google sign-in, passkeys, email magic links, device sessions, and recovery are the intended native capabilities. A required external identity service is outside the accepted baseline.

These are **accepted architectural decisions**. The protocol flows, persistence contracts, and controls below are the **proposed implementation design** that satisfies them. The security and compatibility proof described in section 14 must validate the details before production authentication is declared complete. Exact dependency versions, token lifetimes, and supported third-party client versions are deliberately unassigned.

The experience must work for Angie: sign in with Google, optionally unlock the Android app using a fingerprint, and keep listening when the phone is locked or connected to Android Auto. Administrative authentication must also remain usable when Google or SMTP is unavailable. The design must not make possession of an administrator UI session a prerequisite for ordinary listening or account recovery.

Related: [decisions](../DECISIONS.md), [API and clients](07-api-and-clients.md), [storage](03-storage-and-media.md), [validation register](../VALIDATION.md), and [acceptance criteria](../ACCEPTANCE.md).

## 2. Module and trust boundaries

`melodee-api` composes `melodee-auth` and the Catalog application services. The auth crate does not depend on the API executable or its HTTP route modules. It exposes typed operations for authentication, sessions, credentials, and effective permissions. Narrow interfaces supply persistence, time, random generation, notification delivery, and protected object storage. This keeps testing practical without turning auth into a separate network service.

```mermaid
flowchart TD
    A[Native and browser clients] --> B[API transport and adapters]
    B --> C[Auth services]
    B --> D[Catalog application services]
    C --> E[Account and session metadata]
    C --> F[Protected credential objects]
    C --> G[Optional identity providers]
    D --> H[Catalog and user state]
```

The API serves protocol responses, redirects, and data. It does not bundle the Auth UI's HTML, JavaScript, styles, or assets. A reverse proxy may expose separately built applications at one HTTPS origin. Packaging several containers in a Compose installation does not collapse their code or release boundaries.

Upstream libraries supply the cryptographic and protocol primitives. Melodee supplies product policy, persistence, and integration. An OAuth client library for contacting Google does not implement Melodee's authorization-server responsibilities for Android, Meloamp, or the CLI. Authorization codes, redirects, client registrations, PKCE, grant binding, refresh handling, and revocation need explicit implementation and review.

## 3. Stable users and credential ownership

A Melodee User has an immutable instance-local identifier. Favorites, ratings, playlists, listening events, preferences, and role assignments attach to that User. Replacing a credential or linking another provider never creates a replacement listener identity.

| Concept | Required data and behavior |
| --- | --- |
| User | Stable identifier, status, display name, independently verified contact information where supplied, account revision |
| External identity | Provider configuration, issuer, subject, owning User, link time; uniqueness within the validated issuer/subject namespace |
| Passkey | Owning User, opaque credential lookup digest, protected object reference, label, verification-related metadata, creation and use times |
| Session | User, client, device, scopes, expiry/revocation state, token-family state, limited activity timestamps |
| One-time transaction | Purpose, owner or pending registration, verifier digest, expiry, binding information, consumed status |
| Automation credential | Owner, purpose, scopes, expiry policy, digest, creation/use/revocation metadata |
| Protocol credential | Owner, compatible adapter, approved auth mechanism, revocation metadata, mechanism-specific persistence |

Provider identity uses the validated issuer and subject. Email is a contact and discovery attribute; it is not an automatic account-linking key. OpenID Connect defines a subject within its issuer, and Google's documentation specifically warns against using email as the account identifier. [OpenID Connect Core](https://openid.net/specs/openid-connect-core-1_0.html#SubjectIDTypes); [Google OpenID Connect](https://developers.google.com/identity/openid-connect/openid-connect).

Linking Google to an existing account requires an authenticated Melodee session and fresh proof of the new identity. If an unauthenticated provider callback has an email that resembles an existing account, guide the user through an existing sign-in or recovery method. Do not silently join accounts. Unlinking must leave a usable sign-in or recovery path; removal of the last administrator's only working credential requires an explicit recovery workflow.

Provider callbacks can update approved profile fields, but cannot grant administrator status, overwrite a deliberately chosen display name, or replace a verified recovery address without the corresponding account workflow.

## 4. Persistence without database binary objects

The absolute database rule applies to authentication as fully as it applies to audio and artwork. PostgreSQL must never contain serialized credential objects, CBOR payloads, key files, certificates, attachments, or other binary objects. Base64, hexadecimal, JSON wrappers, encryption, and compression do not make an object acceptable for database storage.

Normal scalar metadata remains in PostgreSQL: User identifiers, credential labels, counters, times, status, protocol names, token-verifier digests, and protected object references. A token digest is a verifier value; it must not become an excuse to serialize the original secret or an entire credential record into a text column.

The proposed persistence boundary places any required opaque WebAuthn/library object or cryptographic key object in a protected filesystem storage class. PostgreSQL holds its reference and the small semantic fields needed for lookup, concurrency, and lifecycle management. This storage class has no public media endpoint and is available locally to authentication. Its publication, integrity checking, backup, and garbage collection follow [storage](03-storage-and-media.md), with access stricter than ordinary artwork.

The library selection spike must prove that a credential can be loaded, verified, updated, and recovered through this boundary without losing required security state. File publication and database metadata changes are coordinated recoverably; they are not assumed to be a single filesystem/database transaction. A missing or invalid credential object fails that credential's operation safely and yields an actionable administrative diagnostic. It must not create a fallback login.

Protected credential objects use immutable revisions. Verification reads one identified revision, and any resulting object change is written to a new protected file, checked, and made durable before a database reference can select it. The final database transaction uses row locking or equivalent compare-and-set conditions on the expected credential revision, credential status, account security revision, and one-time transaction state. That transaction consumes the eligible challenge, selects the new object revision when needed, updates semantic security metadata, and creates the authorized grant or session together. A conflict requires current-state revalidation or a fresh ceremony; it never permits a stale assertion to overwrite a newer counter, object reference, enrollment, or revocation.

Revocation and enrollment use the same serialization boundary. Enforce credential-identifier uniqueness at commit and serialize checks that prevent removal of the last usable recovery path. Revocation advances the relevant security revision or epoch; grant/session authorization is bound to the applicable current state. If revocation commits before an in-flight assertion's final transaction, that assertion cannot issue a usable grant from the revoked credential. If a grant commits first and revocation follows before the response arrives, subsequent use must still observe revocation. A check made before cryptographic verification is insufficient to authorize the final commit or later use.

The interruption cases have explicit outcomes. A durable object created before a failed database commit is an unreferenced candidate for bounded cleanup after its operation lease expires. A committed reference remains authoritative if the process dies before returning success; replaying the same consumed ceremony cannot mint a second grant. A lost response uses the separately reviewed authenticated retry/recovery contract or a new ceremony, not a transaction identifier as proof of identity. Old object revisions remain until readers and recovery no longer need them. An inconsistent restore or a missing committed object fails closed and enters recovery; the server must not select an older credential revision that could undo a revocation or other security change.

Signing keys, SMTP passwords, Google client secrets, Telegram bot credentials, and similar deployment secrets belong in the configured secret source. Authenticated administration can replace a secret reference or accept a write-only secret input; ordinary configuration reads and diagnostic exports never return the secret. Backup documentation must identify the secret material required for recovery separately from rebuildable caches.

## 5. Browser authentication

The Auth UI performs sign-in, passkey enrollment, linked-identity management, recovery, and session/device management for listeners and administrators. The Admin UI consumes the established session and checks effective permissions. Neither app maintains a separate User database.

The proposed browser session uses an opaque server-managed identifier in a Secure, HttpOnly cookie. The proxy and API agree on the trusted external origin. Host and forwarded headers from an untrusted connection cannot change callback URLs, cookie policy, or security decisions.

Use a documented SameSite policy compatible with the chosen sign-in callbacks. SameSite is one defense, not the complete CSRF policy. State-changing requests validate the session's anti-CSRF token and permitted origin; CORS is an explicit allowlist. A browser credential is never stored in browser local storage to make client code convenient. Auth responses and credential-management views use a cache policy that prevents shared or persistent response caching.

Opening an account page and possessing a valid session does not automatically authorize every action. Credential enrollment/removal, linking identities, issuing protocol credentials, changing recovery contacts, and privileged operations require a recent authentication check appropriate to their impact. The UI explains why renewed proof is required and returns the user to the intended operation.

User-supplied redirect destinations are either registered application callbacks or validated local return paths. They cannot become open redirects to arbitrary external sites. UI errors use stable codes and helpful instructions without disclosing whether an arbitrary email address has an account.

### Passkeys

The relying-party ID and allowed origins are explicit installation configuration. Domain changes require a documented migration plan; a hostname change is not an ordinary cosmetic setting. WebAuthn scopes credentials to a relying party, and verification includes the ceremony's challenge and origin. [WebAuthn Level 3, relying-party operations](https://www.w3.org/TR/webauthn-3/#sctn-rp-operations).

Each enrollment or authentication ceremony uses short-lived, single-use server state with purpose binding. The verified response must correspond to that ceremony and intended account operation. Do not accept a registration response as proof for an unrelated sign-in, or replay an authentication challenge to authorize a different action. Authenticator metadata and counters are handled through the selected library; Melodee must not invent a counter-only rule that rejects legitimate synced passkeys.

Single-use consumption is an atomic state transition, not a read followed by an unconditional update. Concurrent submissions of the same response can produce at most one successful committed ceremony. The transaction rechecks purpose, expiry, account status, and the credential/security revisions described in section 4, including when verification work occurred outside the transaction. An enrollment that races account disablement, credential removal, or another enrollment must resolve through those checks rather than last-write-wins persistence.

Provide clear labels for multiple passkeys and a way to remove a lost device's credential. Do not promise that “fingerprint” is the only verification method: the authenticator may offer another biometric or device unlock method. The server receives protocol proof, not a fingerprint template.

### Google sign-in

Configure Google as an optional OIDC provider. Validate token signature and provider metadata, issuer, audience, expiry, nonce, and the initiating authorization transaction using a maintained implementation. Request only profile/contact scopes needed for Melodee sign-in. A successful Google response authenticates an external identity; account status and Melodee permissions are checked separately.

When Google is unavailable, existing valid Melodee sessions continue within their normal policy. Users with another enrolled method can sign in through it. A provider outage must not revoke unrelated sessions, repeatedly retry on every playback request, or create replacement users.

### Magic links

Magic links are optional email-based proof, not a dependency of every login. Their secrets are random, narrowly scoped, expiring, single-use, and stored as verifiers. Link requests are rate limited by account hints and request source without exposing account existence.

The email link opens an Auth UI confirmation page. Merely fetching the URL must not consume the credential: mail scanners and preview fetches are not user approval. Final consumption is a deliberate, bound operation. The design must resolve cross-device use and the original sign-in transaction without allowing an unrelated browser to capture the result. This is a required flow test, not an assumption that a GET callback is sufficient.

Do not load third-party analytics or arbitrary external content on a page carrying authentication material. Redact callback/query values in proxy and application logs; clear sensitive navigation state after processing.

## 6. Native and CLI authorization

Android and Meloamp are public clients. Use an external system browser or appropriate system browser tab for the Melodee authorization flow, authorization code exchange, and PKCE. Register exact platform-appropriate redirects and bind the result to the initiating client transaction. No reusable client secret embedded in the installed app is treated as confidential. This follows the native-app direction in [RFC 8252](https://www.rfc-editor.org/rfc/rfc8252).

The native client signs in to Melodee. Google may participate inside that flow, but a Google bearer token is not a substitute Melodee API credential. Native provider-specific UX can be added only with equivalent server-side identity validation and account-linking behavior.

The CLI supports browser authorization for an interactive terminal and device authorization for a headless session. The device flow displays the verification destination and user code, obeys polling instructions, and distinguishes pending approval, denial, expiry, and retry throttling. [RFC 8628](https://www.rfc-editor.org/rfc/rfc8628.html) defines these device authorization behaviors. The browser approval page clearly identifies the requested Melodee instance, client, and scope; it does not ask users to approve an unexplained code from an unsolicited message.

For unattended scripts, users create scoped, revocable automation credentials with expiry. A script receives only the permissions it needs. Creating an automation credential requires interactive authorization; possession of a playlist-import credential does not permit creating more credentials or escalating to platform administration.

## 7. Sessions, refresh, and revocation

The initial preference is opaque random tokens with server-side verification and lifecycle records. This keeps revocation and permission changes under Melodee's control. JWT access tokens are not required by the product; adopting them later would need a concrete benefit and a revocation model.

| Credential class | Proposed lifecycle |
| --- | --- |
| Browser session | Inactivity and maximum age policies; server revocation; step-up freshness tracked independently |
| Native access token | Short lifetime and limited scopes; no User/role assumptions from unchecked client input |
| Native refresh token | Rotated token family, bound to the authorized client/session; replay handling and expiry |
| Authorization/device/magic token | Single purpose, short-lived, consumed once, verifier retained only as needed |
| Automation token | Explicit scopes, expiry, owner-visible activity, individual revocation |
| Compatibility credential | Adapter-specific contract; separate from native credentials and explicitly labelled |

Exact durations belong in validated defaults and typed configuration, not in this architectural decision. They must balance unattended listening, lost-device exposure, and administrative control.

Refresh rotation needs an atomic family-state transition. The clients serialize refresh attempts for one session, including multiple playback/network requests. A request that loses the response must have a deliberately designed recovery path. A blanket grace period that accepts any old token repeatedly would undermine replay detection. RFC 9700 requires a replay-detection approach for refresh tokens issued to public clients; rotation is one approach. [RFC 9700, section 4.14](https://datatracker.ietf.org/doc/html/rfc9700#section-4.14).

The proof of concept must test simultaneous requests, process crashes around token persistence, network retries, stolen old tokens, logout, and administrator revocation. The chosen retry solution must preserve replay detection and respect the database object prohibition. Until this is proven, “rotate refresh tokens” is an incomplete implementation description.

Removing a device revokes its sessions and compatible credentials, not the entire User. Disabling an account blocks new grants and subsequent authorized requests. Permission changes invalidate affected authorization decisions promptly; long-lived caches do not preserve administrator privileges after removal.

An already delivered audio byte cannot be recalled. The precise policy for an in-progress stream after revocation must be documented and tested, including new range requests and reconnections. New media requests always recheck the applicable session or share grant.

## 8. Android biometrics and desktop storage

Remote account authentication and local app unlock are separate controls. Android's Credential Manager handles supported credential exchange; Biometric Prompt can handle local renewed verification. The Android documentation distinguishes initial credential sign-in from subsequent local verification. [Credential Manager](https://developer.android.com/identity/credential-manager); [biometric authentication](https://developer.android.com/identity/sign-in/biometric-auth).

For Melodee, optional local biometric unlock protects interactive access to the app and sensitive account actions. Its policy must not require a fingerprint every time background playback refreshes a token. Android Auto, locked-screen controls, process recreation, and a temporary network loss are acceptance scenarios. Protected token storage and authentication-bound keys must be selected with those lifecycle requirements in mind, rather than assuming every Keystore configuration has the same behavior.

Meloamp keeps credentials and refresh logic in its privileged main process. The renderer receives only narrow playback/account operations. It cannot ask a generic IPC method to read arbitrary files or return tokens. External sign-in navigation opens through the permitted system-browser flow; remote pages do not gain Node access. Electron's own security guidance is the baseline for renderer isolation and IPC review. [Electron security](https://www.electronjs.org/docs/latest/tutorial/security).

Use the operating system's protected credential facilities for persistent desktop sign-in. Electron documents materially different storage behavior across platforms, including Linux configurations without a usable secret store. Melodee must detect that state and use an explicit session-only or user-selected recovery behavior instead of claiming secure persistence while using an unprotected fallback. [Electron safeStorage](https://www.electronjs.org/docs/latest/api/safe-storage).

## 9. Compatibility authentication

OpenSubsonic and Jellyfin compatibility are required for personal production cutover. Native passwordless authentication does not, by itself, make existing third-party clients compatible. The supported client/version matrix must record the actual authentication mechanism each client can use.

For OpenSubsonic clients that support it, the current API-key extension is the preferred candidate. The extension requires a way to view and revoke keys and specifies keys without expiry. Therefore a conforming protocol key is distinct from a native expiring automation token. Do not advertise that extension while silently applying a conflicting expiry contract. [OpenSubsonic API-key authentication](https://opensubsonic.github.io/docs/extensions/apikeyauth/).

Legacy token/salt authentication computes `md5(password + salt)` using the supplied salt. A one-way stored password verifier cannot reconstruct the original secret to perform that computation. The official API reference identifies this server-side secret-storage problem. [OpenSubsonic API reference](https://opensubsonic.github.io/docs/api-reference/).

The implementation spike must establish whether the actual required clients support API keys, another acceptable mechanism, or require a deliberately isolated compatibility secret design. It must not store a user's Google credential, their passkey material, or a native account password for this purpose. Any proposal involving recoverable application-specific secrets requires explicit threat analysis, protected non-database storage, backup/revocation design, and a narrowly defined adapter. No insecure legacy mechanism becomes enabled merely because an endpoint stub exists.

Recoverable legacy secrets are not a selected default. Complete the required client/version/authentication matrix first; only then choose and document the minimum compatible mechanism. A hypothetical desire to support every legacy client is not a reason to enable recoverable secrets for all installations.

Jellyfin's current SDK exposes user-name/password authentication and Quick Connect methods. Those are protocol capabilities to assess against chosen clients, not evidence that every client supports every method. [Jellyfin authentication request](https://typescript-sdk.jellyfin.org/interfaces/generated-client.AuthenticateUserByName.html); [Jellyfin AuthenticationApi](https://typescript-sdk.jellyfin.org/classes/generated-client.AuthenticationApi.html).

A proposed Jellyfin-compatible application credential may be entered in a client's expected credential field, then exchanged for a revocable adapter session. Its user permissions remain constrained by Melodee and cannot grant Admin UI access. Exact request/header formats, device attribution, token revocation, and client retry behavior must be tested using pinned client versions. The design must not claim complete Jellyfin server parity.

Every adapter redacts credential-bearing headers, query parameters, and request bodies at the proxy and application layers. TLS is required for remote deployments. Query credentials are never allowed to enter analytics, diagnostics, browser referrers, or ordinary access logs.

## 10. Permissions and public access

Authorization belongs in server application services. Hiding a button, separating route prefixes, or signing in to an Admin UI is not an authorization boundary.

The baseline distinguishes listeners, editors, and administrators. Capabilities are explicit enough to separate Catalog editing from user management, secrets, storage configuration, job controls, and destructive maintenance. Users may manage their own preferences and playlists; an editor cannot inspect another listener's private history merely because both use the same Catalog.

Public sharing uses a separate, narrow grant. A share exposes only its permitted content and operations, with individual revocation and any configured expiry. It does not confer a listener session, general search, account discovery, provider access, storage paths, or unrestricted navigation through related entities. Resolve Release membership and media access through the grant, including pagination, artwork, and range requests. Share pages require a separate browser delivery surface, as specified in [API and clients](07-api-and-clients.md).

Derived caches include the authorization context when their contents vary by User or grant. Public artwork bytes can be reused internally, but a cache hit must not bypass a required access decision. Private playlists, personalized MQL results, favorites, and listening statistics cannot share an anonymous response-cache key.

## 11. Bootstrap and recovery

The first administrator is created through a controlled, one-time local bootstrap operation. There is no published default password or permanently open setup endpoint. The local maintenance utility verifies the installation's administrative access boundary, creates a short-lived bootstrap transaction, and closes bootstrap after successful enrollment.

Ordinary recovery offers previously enrolled methods and a documented recovery mechanism. Administrator-assisted recovery must be auditable and must not display the user's existing secrets. Local emergency recovery can establish a fresh credential or revoke sessions after proving installation-level control; its output is purpose-limited and never inserted into normal logs.

Registration is closed or invitation-based by default. Invitation redemption is single-use and bound to the intended policy. Changing a provider or email configuration must not accidentally turn a private installation into unrestricted registration.

The legacy C# export is a source for listener identity and state mapping, not an instruction to activate old password hashes, session tokens, role claims, or private credential objects. Migration assigns accounts through the controlled workflow in [migration](08-migration.md), then imports authorized state to those accounts.

## 12. Auditing and operational visibility

Record compact security events: credential additions/removals, identity links, invitations, administrative recovery, important session revocations, role changes, and repeated suspicious failures. Store actor, target, time, outcome, stable reason code, and correlation reference as appropriate. Do not store token payloads, arbitrary request bodies, full provider responses, or biometric data.

Authentication diagnostics should distinguish configuration failure, unavailable provider, expired transaction, revoked session, and denied permission. Ordinary listener errors remain understandable; operator-only details are restricted. Rate-limit counters and transient challenge state are bounded and cleaned. Security audit retention is a documented policy rather than unlimited accumulation in PostgreSQL.

## 13. Failure and abuse cases

| Scenario | Required result |
| --- | --- |
| A Google email matches an existing account | No automatic link; require authenticated linking or recovery |
| Mail scanner opens a magic link | No consumed credential or completed login on fetch alone |
| A callback has the wrong origin, nonce, redirect, or PKCE verifier | Reject without creating or altering a session |
| Concurrent assertions update the same credential object | Compare revisions at commit; no stale overwrite or lost security update |
| The same one-time ceremony is submitted twice | At most one committed consumption and authorized result |
| Credential revocation races an assertion or enrollment | Serialize the final decision; no usable grant based on now-revoked state |
| A process dies between object publication and metadata commit | Reconcile the orphan or committed revision without rolling security state backward |
| Two concurrent requests refresh one device session | Controlled transition; no unexplained sign-out loop or replay bypass |
| An old refresh token is replayed | Apply the reviewed replay response; do not accept unlimited retry grace |
| Android Auto plays with the phone locked | Valid playback continues without demanding local biometric interaction |
| The desktop secure store is unavailable | Explicit session-only/recovery behavior; no silent unprotected persistence |
| An editor calls user-management endpoints | Server denies the operation regardless of UI or token provenance |
| A shared Track is requested through an unrelated share | Deny access even if its bytes are cached |
| A protected passkey object is absent after restore | Fail that credential safely and offer authorized recovery |
| The provider and SMTP are both down | Existing sessions and independent enrolled methods remain usable within policy |

## 14. Delivery gate and unresolved details

Before auth is production-ready, demonstrate one complete flow through each deployed client class, credential persistence outside database binary storage, lost-device recovery, and revocation during playback. Exercise negative protocol cases with meaningful integration tests. Obtain an independent security review of the implemented authorization and recovery flows.

The validation register must resolve: Rust library selection and maintained versions; licensing and transitive dependencies; protocol credential coverage for required clients; token rotation retry semantics; cookie/origin deployment settings; passkey object lifecycle; Android background storage behavior; and the recovery/backup procedure. None changes the accepted native-auth direction without an explicit design change.

External specifications and official documentation linked in this file were consulted on 2026-11-28 in the user's America/Chicago timezone. They establish protocol constraints; the Melodee policies described above remain implementation requirements or explicitly identified proposals, not claims that these features already exist.
