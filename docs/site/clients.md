---
title: Listening clients
---

Melodee separates the self-hosted server distribution from independently installed listener applications. Confirm the supported versions against actual release evidence before relying on a client in daily use.

| Client or interface | Status to check |
| --- | --- |
| [Melodee Android](https://github.com/melodee-project/melodee-android-app) | Native API adoption, authentication, buffering and playback on real devices. |
| Android Auto | Physical device, car integration, navigation and continuous playback. |
| [MeloAmp](https://github.com/melodee-project/meloamp) | Native API, login, playback and listener-state synchronization. |
| OpenSubsonic | Music-client compatibility, credential setup and supported operations. |
| Jellyfin-compatible interface | Music-only supported surface; not a general Jellyfin server replacement. |

The presence of an interface in the API is not a compatibility certification for every player. The [component documentation](/docs/site/components/) records the exact imported revisions and explicitly unqualified compatibility declarations. Use the API's published compatibility documentation and the distribution's real-client qualification results. Do not assume the new distribution includes mobile or desktop installers.

Authentication, playlists, favorites and listening history should be exercised across clients against an isolated test catalog. Do not share tokens or disable TLS validation to make an incompatible client work.

## Connect a Jellyfin-compatible client

The Jellyfin-compatible interface is part of the Melodee API and is **enabled by
default**; there is no enable/disable setting. It is served from the same HTTPS
edge as the rest of the product, at the server root. There is no `/jellyfin` or
`/emby` path prefix.

1. Make the edge reachable from the client's network. The bundled Compose stack
   binds the HTTPS port to loopback by default; set `MELODEE_BIND_IP` to the LAN
   or VPN address the client can reach and allow the port in the host firewall.
2. Use `https://<MELODEE_HOSTNAME>` as the server URL. The edge rejects a request
   whose `Host` header differs from the configured hostname, so do not connect by
   bare IP address.
3. Install the edge certificate (or its issuing CA) on the client. The bundled
   edge serves TLS only.
4. In the Admin UI open **Users & Access → Compatibility Credentials**, create a
   `jellyfin` credential for the listener account, and copy the one-time
   username and secret.
5. Sign in with the compatibility username and secret. The username is the
   account's identifier without hyphens, not the display name or e-mail address.
6. Jellyfin's public user list is intentionally empty: Melodee never enumerates
   accounts. Sign in manually with the credential from step 4. The authenticated
   `/System/Info` endpoint and the `Authorization: MediaBrowser …, Token=…`
   header (or `X-Emby-Token`) are accepted for clients that probe them.

A successful connection can be checked from the client side by opening
`https://<MELODEE_HOSTNAME>/System/Info/Public`. The System → Doctor view also
reports compatibility-credential readiness and configuration warnings.
