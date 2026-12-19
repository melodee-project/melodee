# Public listener profile mockup

A concept for an opt-in, anonymously viewable listener profile in Melodee. The
mockup is a self-contained static page in `index.html`; `desktop.png` is the
1440 px rendering and `mobile.png` is the 390 px rendering.

## Design direction

- Dark-first music surface with the same indigo primary (`#6355e9` / `#4338ca`)
  and cool neutral hierarchy as the Melodee Operations design system.
- The committed Melodee Spectrum badge is used for the header mark and as a
  banner watermark. The spectrum gradient appears only as a thin accent, avatar
  ring and chart highlight — not as body colour.
- Inter is used throughout; headings use tighter tracking than body copy.
- Content is grouped as: identity and visibility, all-time numbers, top artists,
  most-played Tracks, listening rhythm, public playlists, top releases and
  recently played.

## What is already in the authenticated profile contract

`GET /api/v1/profile` already exposes the shape this page needs after a public
projection: display name, creation time, avatar revision, qualified plays,
played time, distinct artists/releases, top artists, top Tracks, top releases,
thirty-day activity and recent qualified plays. Sharing currently applies to
playlists, releases and Tracks through the share endpoints.

## What the concept proposes

- An opt-in public profile projection with a stable shareable link.
- Public-safe identity fields: display name, handle and a short bio. A handle
  and bio do not exist in the profile contract today.
- Genre chips on the profile.
- Public playlists listed on the profile.
- A separate public view of recent listening highlights. The authenticated
  profile also contains devices, sessions and credentials; those are
  deliberately absent here.

A public profile must not expose contact addresses, token digests, credential
secrets, sessions, devices, now-playing state or account settings. If this
concept is implemented, the public response should be a purpose-built
projection rather than a redacted copy of the private profile aggregate.

## Presentation notes

- The layout is responsive: the side column becomes two columns at tablet width
  and one column on narrow screens; the top-artist row scrolls horizontally on
  mobile.
- The mockup uses the dark presentation. A light presentation should use the
  existing Operations light tokens rather than inventing a second palette.
- Buttons and links are inert; they exist to show hierarchy and affordance.

## Implementation status

The implemented API and Auth UI follow this mockup's layout. The public page
uses the editable tagline, display name, verified-email display, website-URL
display and avatar; the handle and genre chips shown in the original concept are
not part of the implemented surface. The Share action copies the canonical
profile-key URL. See [ADR-0095](../../ADR/0095-public-listener-profiles.md) and
[public listener profiles](../../../api/docs/public-profiles.md).
