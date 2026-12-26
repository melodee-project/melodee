---
title: "Public sharing"
sidebar_label: "Public sharing"
slug: "/melodee-api/public-sharing/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-api" data-source-path="api">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/api">melodee-project/melodee</a> under <code>api/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>1.20.1</code>. License MIT. Status: distribution 1.20.1 candidate; container image published to GHCR with a registry-confirmed pinned digest; not independently production-qualified or security-reviewed. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

An account owner can explicitly share **one** static or concert playlist, one
Release, or one Track. A share never grants access to the Catalog as a whole and
never exposes the owner's favorites, ratings, dislikes, listening history,
preferences or account identity. The API stays headless: recipient-facing pages
belong to a separate application.

## Owner operations

| Operation | Notes |
|---|---|
| `POST /api/v1/shares` | `{targetKind, targetId, expiresInDays?, maxUses?}`; default 30 days, max 365 |
| `GET /api/v1/shares` | Inventory; the token is never listed |
| `DELETE /api/v1/shares/{id}` | Immediate revocation |

The response to creation contains the recipient `token` exactly once and a
relative `sharePath` (`/api/v1/public/shares/{token}`). The owner composes the
absolute URL from `MELODEE_PUBLIC_BASE_URL`. PostgreSQL stores only the SHA-256
digest, so a database read cannot reproduce a working link.

Limits: at most 200 active shares per account; `maxUses` bounds metadata opens
(1–100000). Dynamic playlists are refused because their contents depend on private
listener state. Playlist shares require ownership; Release/Track shares name a
catalog entity explicitly.

A successful metadata open consumes one use and starts (or renews) a **bounded
playback-authorization window** of one hour, capped by the share expiry. Streaming
while that window is valid does not consume metadata uses, so a one-use link can
play its content. After the window ends, playback requires another metadata open;
if the metadata budget is exhausted, no new authorization can be created. Share
revocation and expiry end playback immediately.

## Recipient operations (public, token-authenticated)

| Operation | Notes |
|---|---|
| `GET /api/v1/public/shares/{token}` | Kind, target title, expiry, playback-window end and a bounded page of entries; `cursor` is the opaque `nextCursor` from the previous page |
| `GET /api/v1/public/shares/{token}/tracks/{track_id}/stream` | `Range`/`ETag`/`206`/`416` exactly like authenticated streaming |

Each entry carries `trackId`, `title`, `durationMillis`, optional `position`,
`discNumber`, `section`, `note`, `playable` and a `streamPath` only when playable.
Unavailable or redirected Tracks are resolved to canonical identity, marked
`playable: false` and never fail the whole page. Pages use a stable composite
cursor: `(position, entry id)` for playlists and `(discNumber, position, membership
id)` for Releases. A malformed or wrong-scope cursor is `400` and does not consume
a metadata use.

Expired, revoked, use-exhausted and unknown tokens are indistinguishable (`404`).
Tracks outside the shared scope are `404`. A merged (redirected) Track resolves to
its canonical identity.

## Abuse prevention and resource limits

* 256-bit random token, digest-only storage, constant lookup;
* required expiry and optional metadata-open budget, both re-checked per request;
* a separate one-hour playback window, renewed only by a metadata open and ended by
  expiry or revocation; ranges do not consume metadata uses;
* immediate revocation;
* per-account active-share cap;
* bounded pages (`limit` ≤ 100) and no catalog-wide listing;
* a bounded 30-day access ledger (`public_share_access`) pruned by the Cleanup job;
* authentication is not bypassed for owner routes; public routes expose only the
  shared scope.

There is no per-IP rate limiter inside the API. Deployment must front the public
share routes with reverse-proxy rate limits; this is recorded as an operational
requirement rather than silently assumed.

## Browser surfaces

The recipient experience is the anonymous Auth UI route
`/auth/share/{token}` (`auth-ui/src/routes/SharePage.tsx`). It:

1. reads the token from its own route and never persists or logs it;
2. calls `GET /api/v1/public/shares/{token}` with credentials omitted and renders
   only the returned entries, with a bounded "Load more Tracks" continuation;
3. uses the returned `streamPath` verbatim for playback (the browser's media
   element sends the ranges);
4. handles `404` as "this share is no longer available" without distinguishing
   expired, revoked or unknown links;
5. never calls an owner or account endpoint with the recipient token.

The Auth UI nginx configuration disables access logging for `/auth/share/`, so the
token never reaches a proxy log; the edge keeps access logging off entirely.

Owner management is the Admin UI page `/admin/library/shares`
(`admin-ui/src/features/sharing/SharesPage.tsx`): create a link for one Track,
Release or Playlist with an expiry and optional open budget, review the inventory,
and revoke a share. The recipient link is `${origin}/auth/share/{token}` and is
shown exactly once, held only in component memory.

## Verification

`tests/api_v1.rs::public_shares_are_explicit_bounded_revocable_and_scope_limited`
covers digest-only storage, owner inventory without tokens, recipient scoping (no
favorite/rating/owner fields), ranged streaming with strong ETag, out-of-scope
`404`, use-budget exhaustion, Release and Track shares, dynamic-playlist refusal,
cross-account revocation denial, immediate revocation, expiry and invalid tokens.
`public_share_pagination_is_stable_for_duplicates_and_multi_disc` covers duplicate
occurrences, multi-disc ordering, exact page boundaries and malformed cursors;
`one_use_share_authorizes_bounded_playback_and_revocation` covers concurrent opens,
one-use playback, ranges, exhaustion, revocation and window expiry.


## Dynamic playlist sharing boundary

"Public" on a dynamic definition means visible to authenticated accounts; it
does not create an anonymous share. Anonymous share creation continues to reject
dynamic definitions. An explicit evaluated snapshot is a static artifact and may
use normal static playlist sharing policy if the operator separately imports it;
exporting a snapshot never creates a static playlist or an anonymous share.
