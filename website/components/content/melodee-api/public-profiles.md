---
title: "Public listener profiles"
sidebar_label: "Public profiles"
slug: "/melodee-api/public-profiles/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-api" data-source-path="api">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/api">melodee-project/melodee</a> under <code>api/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>1.18.0</code>. License MIT. Status: distribution 1.18.0 candidate; container image published to GHCR with a registry-confirmed pinned digest; not independently production-qualified or security-reviewed. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

An account owner can opt in to a public listener profile. A public profile is a
purpose-built, bounded projection of listening highlights; it is not a redacted
copy of the private `Profile` aggregate. The private aggregate contains device,
session and compatibility-credential inventory and is never anonymous.

Governing record: [ADR-0095](https://github.com/melodee-project/melodee/blob/main/design/ADR/0095-public-listener-profiles.md).
API changes are additive under `/api/v1` (ADR-0016).

## Public URLs and identifiers

The public page is served by the Auth UI at:

- `/user/{profileKey}`
- `/user/{verifiedEmail}`

`profileKey` is a stable, random, non-secret 32-character lowercase hexadecimal
identifier per account. It is not an API, automation, session or compatibility
credential. The public API also accepts the account public id as an identifier.

The email URL resolves while the account is active, the profile is public and the
address is a verified active contact. It remains available when the owner hides
the email from the page; the display switch controls what the page reveals, not
whether the public URL resolves. Unknown, private, disabled and retired-contact
identifiers all return the same `404`.

The owner sees the stable key, canonical path and (when a verified email is
selected) email path through `GET /api/v1/profile/settings`.

## Owner operations (interactive)

Both operations are interactive-only. An automation credential is rejected
because the response can include a selected contact address. Mutations require a
recent interactive authentication and are audited.

| Operation | Notes |
|---|---|
| `GET /api/v1/profile/settings` | Current visibility, display name, tagline, email display choice, selected verified email, website URL display choice, avatar revision, `profileKey`, `profilePath` and `emailPath` |
| `PATCH /api/v1/profile/settings` | Partial update of `isPublic`, `displayName`, `tagline`, `showEmail`, `email`, `websiteUrl` and `showWebsiteUrl`. Absent fields are unchanged; explicit `null` clears a nullable field |
| `POST /api/v1/profile/avatar` | Upload or replace the account avatar; JPEG/PNG up to the configured artwork maximum (default 50 MiB); recent auth |
| `DELETE /api/v1/profile/avatar` | Remove every avatar revision and its derivatives; recent auth |
| `GET /api/v1/profile/avatar` | Existing self avatar read (interactive or `listener.read` device credential) |

Settings validation:

- `displayName` is 1–200 characters and follows the active-account normalized
  duplicate rule (`409 account_exists` for a duplicate).
- `tagline` is at most 200 characters; empty string or explicit `null` clears it.
- `showEmail: true` requires a selected verified active email. If no email is
  selected, the first verified active contact by creation order is selected. A
  selected contact must belong to the account and be verified and active;
  retiring it clears the selection and switches email display off in the same
  transaction.
- `websiteUrl` is a bounded absolute HTTP(S) URL (at most 500 characters) without
  embedded credentials. `showWebsiteUrl` controls whether it appears publicly.
- `isPublic` defaults to `false`. A private profile is `404` on every public
  route.

Avatar bytes stay in the existing artwork/Storage Volume pipeline and are never
stored in PostgreSQL.

## Public operations (anonymous)

| Operation | Notes |
|---|---|
| `GET /api/v1/public/profiles/{identifier}` | Public profile projection; optional `timezone` query (default UTC) for the 30-day day buckets |
| `GET /api/v1/public/profiles/{identifier}/avatar` | Current avatar bytes; `no-store`; `404` when the profile is not public or no avatar exists |

The public profile document contains:

- stable `profileKey` and canonical `profilePath`;
- display name, tagline, creation time and avatar URL when an avatar exists;
- the selected verified email only when `showEmail` is on;
- the website URL only when `showWebsiteUrl` is on;
- all-time qualified-play totals (`qualifiedPlays`, `playedMillis`,
  `distinctTracks`, `distinctArtists`, `distinctReleases`);
- a bounded 30-day report with totals, day buckets, five top Tracks, five top
  Artists and five top Releases, with representative catalog display context and
  artwork URLs;
- at most 20 recent qualified plays;
- at most 20 active public personal playlists with title, description, kind,
  entry count, update time and artwork URL when assigned.

It never contains contact addresses other than the selected displayed email,
devices, sessions, compatibility credentials, now-playing presence,
favorite/rating/dislike/pin facts, capabilities, account status or account
settings. Public responses are `no-store`, so switching visibility off takes
effect on the next request.

## Browser surface

The Auth UI serves the anonymous page `/user/{identifier}` outside the
session/capability provider tree. It fetches only the public profile endpoint
with credentials omitted, does not persist the identifier in browser storage,
does not call account, session, capability or refresh endpoints, and renders one
unavailable state for unknown/private profiles. The existing `noindex` policy is
retained. The Share action copies the canonical profile-key URL, not the email
URL.

The edge routes `/user/` to the Auth UI and `/api/v1/public/profiles/` to the API.
The public profile API has a per-source edge rate limit. The edge access log
records only a route class (`profile`), and the API access log redacts the
profile identifier segment, so email addresses and profile keys do not enter
logs.

## Verification

- `tests/api_v1.rs::public_profile_settings_and_projection_are_opt_in_and_owner_controlled`
  covers opt-in visibility, 404 equivalence, settings validation, display-name
  uniqueness, verified/owned email selection, email and website display flags,
  contact retirement cleanup, identifier resolution by key/account/email,
  automation denial, recent-auth enforcement, disabled-account hiding and the
  absence of private fields.
- `tests/api_v1.rs::self_and_public_profile_avatars_use_the_avatar_pipeline`
  covers self upload/delete, Storage Volume bytes, public avatar scoping and
  `no-store`.
- `auth-ui/src/routes/PublicProfilePage.test.tsx` covers anonymous rendering,
  no session/capability request, unavailable/rate-limit/retry states, the share
  action and browser-storage hygiene.
- `api/src/http/mod.rs::public_profile_identifiers_are_redacted_from_access_logs`
  covers log redaction.
- The edge and distribution checks cover `/user/` routing, the public profile API
  rate limit and the route-class mapping.
