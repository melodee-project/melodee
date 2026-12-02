# Design authority and technical sources

The accepted product decisions come from the user's design conversation and subsequent corrections. The seven supplied reference files ground historical-data requirements; [REFERENCE-ANALYSIS](evidence/REFERENCE-ANALYSIS.md) records their scope and limitations, and [reference-statistics.json](evidence/reference-statistics.json) identifies exact source bytes without redistributing private exports.

The primary technical references below were consulted for this baseline. They support protocol and provider constraints, not claims that a Melodee implementation already passes them. Versionless documentation and provider terms must be checked again when selecting/pinning dependencies and enabling adapters. The baseline date is November 28, 2026 in America/Chicago.

## Authentication and client security

| Primary source | Used for |
|---|---|
| [RFC 8252 — OAuth for native apps](https://www.rfc-editor.org/rfc/rfc8252) | External browser authorization, public-client assumptions, redirect and PKCE considerations |
| [RFC 8628 — Device authorization](https://www.rfc-editor.org/rfc/rfc8628.html) | CLI/headless user-code flow and polling/expiry semantics |
| [RFC 9700 — OAuth security best current practice](https://datatracker.ietf.org/doc/html/rfc9700#section-4.14) | Refresh-token replay detection and current OAuth security constraints |
| [OpenID Connect Core](https://openid.net/specs/openid-connect-core-1_0.html#SubjectIDTypes) | Issuer/subject identity and provider validation |
| [Google OpenID Connect](https://developers.google.com/identity/openid-connect/openid-connect) | Google-specific identity and validation guidance |
| [WebAuthn relying-party operations](https://www.w3.org/TR/webauthn-3/#sctn-rp-operations) | Credential ceremonies, origin/relying-party validation and library requirements; implementation must pin a supported specification/library combination |
| [Android Credential Manager](https://developer.android.com/identity/credential-manager) | Platform credential integration |
| [Android biometric authentication](https://developer.android.com/identity/sign-in/biometric-auth) | Separation of account sign-in and local verification |
| [Electron security](https://www.electronjs.org/docs/latest/tutorial/security) | Renderer isolation, IPC boundaries and remote-content handling |
| [Electron safeStorage](https://www.electronjs.org/docs/latest/api/safe-storage) | Platform differences in protected desktop persistence |

## Compatibility and wire contracts

| Primary source | Used for |
|---|---|
| [OpenSubsonic API reference](https://opensubsonic.github.io/docs/api-reference/) | Adapter authentication and general protocol boundary |
| [OpenSubsonic API-key extension](https://opensubsonic.github.io/docs/extensions/apikeyauth/) | Protocol-key lifecycle and revocation, distinguished from native automation tokens |
| [OpenSubsonic stream endpoint](https://opensubsonic.github.io/docs/endpoints/stream/) | Raw/transcoded streaming request semantics and separation from playback reporting |
| [Jellyfin authentication request model](https://typescript-sdk.jellyfin.org/interfaces/generated-client.AuthenticateUserByName.html) | An official generated client contract to investigate against actual required clients |
| [Jellyfin authentication API](https://typescript-sdk.jellyfin.org/classes/generated-client.AuthenticationApi.html) | Authentication/Quick Connect candidate compatibility surface; not a universal client support guarantee |
| [RFC 8259 — JSON](https://www.rfc-editor.org/rfc/rfc8259.html) | Structured JSON serialization and escaping |
| [RFC 9457 — Problem Details](https://www.rfc-editor.org/rfc/rfc9457.html) | Candidate structured native API error convention |
| [OpenAPI specification](https://spec.openapis.org/oas/latest.html) | Contract definition; supported version/tooling chosen and pinned at implementation |

## Storage, metadata, jobs, and taxonomy

| Primary source | Used for |
|---|---|
| [FFmpeg libmp3lame documentation](https://ffmpeg.org/ffmpeg-codecs.html#libmp3lame) | Encoder controls; the chosen 320 kbps CBR/48 kHz profile remains a Melodee product policy to verify with actual builds |
| [PostgreSQL SELECT locking](https://www.postgresql.org/docs/current/sql-select.html#SQL-FOR-UPDATE-SHARE) | Queue claim mechanism candidates and limitations; not a substitute for leases, fencing or resource accounting |
| [MusicBrainz database downloads](https://musicbrainz.org/doc/MusicBrainz_Database/Download) | Availability and processing of reference snapshots |
| [MusicBrainz data licensing](https://musicbrainz.org/doc/About/Data_License) | Dataset-subset license distinctions to review before redistribution/use |
| [Cover Art Archive API](https://musicbrainz.org/doc/Cover_Art_Archive/API) | Artwork adapter capability, distinct from rights to use individual images |
| [Fanart.tv API](https://api.fanart.tv/) | Candidate artwork integration requiring its own capability/usage validation |
| [TheAudioDB API](https://www.theaudiodb.com/free_music_api) | Candidate artwork/metadata integration requiring its own capability/usage validation |
| [Telegram Bots FAQ](https://core.telegram.org/bots/faq#how-can-i-message-all-of-my-bot-39s-subscribers-at-once) | Delivery-rate constraints and bounded retry design |
| [ID3v2.3 specification and ID3v1 genre appendix](https://id3.org/id3v2.3.0) | Source vocabulary/numeric mapping reference; the exact Melodee registry is pinned separately and includes its explicit Christmas category |

## Sources intentionally not treated as authority

The duplicate report's SQL is not an approved migration script. Its cause diagnosis is not a fresh code audit. Empty legacy playlist exports are not proof that playlist migration works. Reported database sizes and timings are not controlled benchmark results. Candidate dependency names are not assertions of current license guarantees or final version selections.

Music providers' entity vocabularies and ID types remain typed external evidence. They do not force the native product to adopt an edition hierarchy or abandon the Artist/Release/Track model.

## 0.2.0 design inputs

The subsequent design conversation (November 29, 2026) includes the user's Track/Release validation notes, metadata source inventory, bit-based quality proposal and C# Track column list, followed by approval of the independent MQS-M/AQS, fact mask and deterministic policy refinement. The user then required statistics/reporting data capture from the start and approved the reporting proposal. These are product authority for D31–D37. [MQS](architecture/09-mqs.md) maps the quoted schema as reference, not as final DDL; [Statistics and reporting](architecture/10-statistics-and-reporting.md) defines reportable facts. Example weights, thresholds, numeric performance figures and retention settings remain proposed; no new external library/version/terms verification or real-media benchmarking was performed for this revision. The original attachments and their aggregate analysis are unchanged.
