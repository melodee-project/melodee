---
title: "Automation and compatibility credentials"
sidebar_label: "Automation credentials"
slug: "/melodee-auth-ui/automation-credentials/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-auth-ui" data-source-path="auth-ui">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/auth-ui">melodee-project/melodee</a> under <code>auth-ui/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>2026.11.0-rc.0</code>. License MIT. Status: A0–A10 implemented and verified on a disposable real API 1.0.0 stack; not published, tagged or deployed. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

Melodee distinguishes interactive sessions from scoped automation credentials and
player compatibility credentials. The Auth UI never presents one as another.

## Automation credentials

`/auth/account/automation` lists name, purpose, scopes, expiry, revoked state and
last use. Only metadata is listed; the secret is never re-displayed.

Creation:

1. choose a name and purpose;
2. choose the shortest practical lifetime (server maximum 366 days);
3. select the smallest scope set;
4. confirm a recent-auth step-up if the API asks;
5. copy the one-time secret from the reveal dialog and store it in the script's
   secret manager.

The secret exists only in the reveal dialog's component state. Closing the dialog
or leaving the page clears it. It is never put in local/session storage,
IndexedDB, a URL, telemetry or a log. Losing it means revoke and reissue.

Scopes are exactly the API's published vocabulary:

| Scope | Meaning | Elevated |
|---|---|---|
| `catalog.read` | Read catalog data | No |
| `catalog.favorite.write` | Change favorites | No |
| `playback.report` | Report play events | No |
| `reporting.read` | Read reports | Yes |
| `operations.read` | Read operational data | Yes |
| `operations.write` | Change operational controls | Yes |
| `catalog.admin.read` | Read catalog administration | Yes |
| `catalog.admin.write` | Change catalog administration | Yes |

A credential can never exceed the account's grants. The API may refuse an
elevated scope if the account lacks the matching capability; the UI states that
instead of implying capability.

Revocation is immediate. Automation credentials cannot mint other credentials or
manage the account. They are not interactive sessions and do not produce cookies.

## Compatibility credentials

`/auth/account/compatibility` creates per-device credentials for the OpenSubsonic
or Jellyfin adapters. The reveal dialog shows the username and one-time secret;
both are cleared when it closes. These credentials authenticate a player, never a
browser session, and can be revoked immediately.

OpenSubsonic supports `apiKey=<secret>` or `u=<username>&p=<secret>`; token
(`t`/`s`) auth is not offered because the API stores only a digest. Configure the
player with the generated values and the public Melodee origin. The front door
must proxy `/rest/` (and the other compatibility paths) to the API.
