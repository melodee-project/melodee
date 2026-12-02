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
