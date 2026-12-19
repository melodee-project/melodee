---
title: "Account security"
sidebar_label: "Account security"
slug: "/melodee-auth-ui/account-security/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-auth-ui" data-source-path="auth-ui">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/auth-ui">melodee-project/melodee</a> under <code>auth-ui/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>2026.12.2</code>. License MIT. Status: A0–A10 implemented and verified on a disposable real API stack; container image published to GHCR with a pinned digest; not independently security-reviewed. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

The account pages use only published API operations and real server data. They
never invent display names, session metadata, identities, capabilities or
contact state.

## Overview

`/auth/account` aggregates the account's real contacts, passkeys, linked
identities and sessions. It warns when no verified contact, passkey or linked
identity exists. It never shows a raw email address as a "display name" unless
the API supplied it as a contact.

## Contacts

`/auth/account/contacts` lists `id`, normalized email and verified state. Adding
or resending a verification requires a recent sign-in and sends a one-time link.
Opening `/auth/contacts/verify?token=...` removes the token from the URL and
requires an explicit **Verify this email address** action.

Each contact can be removed with `DELETE /api/v1/auth/contacts/{id}` after a
recent interactive authentication. Removal retires the contact and its pending
sign-in, recovery and verification links. The API refuses removal when it would
leave the account with no usable sign-in/recovery path (`409 last_usable_path`);
add or verify another contact, passkey or linked identity first. A contact owned
by another account is handled as an unknown id.

The bootstrap administrator and every invited account (administrator or ordinary
listener) start with an enabled `in_app` subscription at `warning` severity;
existing administrators received the same default through migration `0102`.
Adjust it in Notification Preferences.

## Linked identities

Google identities are listed with provider, issuer, link time and an unlink
action. Linking requires a recent sign-in, a server-issued nonce and a verified
Google ID token. A matching email never links or creates an account. Unlinking is
explicitly confirmed and the API's last-usable-path guard is surfaced.

## Sessions

`/auth/account/sessions` lists the account's interactive sessions with method,
issue time, rotation deadline, absolute expiry and a server-provided `current`
flag. This browser cannot revoke itself from the table; use **Sign out**. Other
sessions can be revoked individually or all at once while keeping the current
browser signed in.

These are interactive sessions, not automation credentials. The API decides
whether a session change needs recent auth; the UI surfaces `403` results and
does not fabricate client-side authorization.

## Passkeys

See [passkeys](/components/melodee-auth-ui/passkeys/).

## Automation and compatibility

See [automation credentials](/components/melodee-auth-ui/automation-credentials/) and the compatibility
section in [operations](/components/melodee-auth-ui/operations/).

## Public listener profile

`/user/{identifier}` is an anonymous, read-only public listener profile. The
identifier is the owner's stable public profile key, account public id or a
verified active email address. The page is outside the session and capability
providers: it requests only `GET /api/v1/public/profiles/{identifier}` with
credentials omitted, makes no account, session, capability or refresh request,
never stores the identifier in browser storage, and keeps the existing
`noindex` policy. Unknown/private profiles share one unavailable state. The
Share action copies the canonical profile-key URL.

Owners configure public visibility, display name, tagline, displayed verified
email, displayed website URL and avatar through the API endpoints
`GET/PATCH /api/v1/profile/settings` and
`POST/DELETE /api/v1/profile/avatar`. The Auth UI does not add an editing form in
this change; the API remains the contract for a user-facing profile editor.
The public page and its privacy limits are documented in
[public listener profiles](https://github.com/melodee-project/melodee/blob/main/api/docs/public-profiles.md).

## Safe continuation

Post-sign-in continuation is limited to exact local account/device routes and to
documented Admin UI route families under the same origin's `/admin/` prefix.
Admin destinations may carry functional query state (`q`, cursor, filter and
action keys); tracking parameters such as `utm_source`, unknown keys and
secret-looking values are removed. Absolute URLs, scheme-relative URLs, encoded
external destinations, fragments, traversal, overlong values and unknown paths
are rejected. A lost continuation leads to a clear account route, never an open
redirect. An Admin UI destination is followed with a document navigation, so the
browser loads the administration application rather than an Auth UI fallback.
