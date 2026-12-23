# Artwork discovery and replacement

Melodee can fill and replace Artist portraits and Release covers from verified
local files and, when explicitly configured, external image providers. The
product behavior is defined by the Artwork PRD in `design/artwork-manager/` and
recorded as ADR-0100 in `design/ADR/` in the source repository.

## What operators can do

- **Find cover / Find Artist image** on the Release or Artist detail page queues
  a durable worker request for a missing primary. The current placeholder stays
  visible until a qualified image is published.
- **Find replacement** records the current image id and revision plus an
  optional reason. The UI defaults to no reason; only an explicit Incorrect
  image choice creates a durable exclusion. The current image remains visible
  until a replacement succeeds; a manual upload made during the lookup makes the
  stale result a no-op.
- **Previous revisions** show dimensions, source kind, recorded provider
  provenance (provider, attribution and match evidence) and retirement time;
  restoring a retained primary creates a new revision and regenerates derivatives
  from the retained original.
- **Rejected images** with the `incorrect` reason are stored as owner/purpose
  exclusions; `different_image` and quality rejections are not permanent
  blacklists. An exclusion can be removed from the artwork panel; it never
  deletes artwork.
- Before contacting remote providers, a primary replacement considers eligible
  additional local artwork with the same purpose and promotes it when it passes
  the current-image, exclusion and quality checks.
- Release Group representative art is skipped for non-studio, virtual or
  source-edition-distinguished Releases. A text-only Release match requires an
  ordered track sequence when source and local tracks are available.
- A poor-quality replacement is accepted only for the same composition, with
  both dimensions at least the current size, at least four times the pixel
  area, and a measured improvement in high-frequency detail; an uncertain
  improvement is sent to review.
- Rejected-image exclusions remain listed separately with their reasons.
- **Search for alternatives** queues a review-only search in the worker, then
  polls the durable request and shows transient candidates with source,
  dimensions and attribution. Provider calls occur only in the worker. Candidate
  bytes remain in process memory for 30 minutes and are never written to
  PostgreSQL or managed storage. Choosing an image revalidates the owner,
  purpose, exclusion/current identity, expected revision and lock before
  conditional publication. The provider URL is never supplied by the browser.
- **Additional Artist gallery images** have their own multi-select replacement
  workflow by image id and revision, independent of Release cover selection.
  Unselected gallery rows and the Artist primary are preserved.
- **Artist Overview** selects Release covers across pages by stable Release id.
  `Find images for selected (N)` confirms missing, existing, manually supplied
  and locked counts on the server. `Find all missing covers (N)` uses the whole
  server-side discography (main Artist plus explicit Release credits) and never
  replaces an existing cover. Replacement and gallery inspections use the
  authoritative `current=primary` owner read rather than a first-page inventory
  guess, so more than ten/fifty gallery rows cannot hide the current image.
- **Operations → Job Schedules** shows the installed **Find missing artwork**
  schedule. Search submissions accept an optional `Idempotency-Key`; an
  identical replay returns the existing batch without new work. The Admin UI
  reuses its key across a failed retry, and the CLI accepts
  `--idempotency-key`. Preview reports
  the raw backlog plus eligible, locked, already
  pending and deferred owner totals without provider calls or artwork changes. Run now creates a bounded manual sweep; pause/resume uses the
  schedule's Enable/Disable control. The worker keeps per-target safe outcome
  codes, next retry time and committed totals.

## Local ingestion

Newly committed Releases run the same classifier-backed local recovery after the
audio effect so named covers and thumbnail fallbacks can fill a missing primary.
Local images are classified using the filename, directory context and resolved
Release/Artist names; typographic apostrophes/quotes and `mini-`/`mini_`
thumbnails are normalized, and Artist-scoped directories never promote a
generic front name to a Release cover. Extra band portraits remain gallery
additional images, while Release front candidates that lose to another front
in the same pass are not added as additional art. Qualifying primary candidates prefer conventional front
names in established order and natural numeric order within each set. Technical analysis (`spectrogram`, `spek`, waveform and
similar) and provenance screenshots are excluded; ordinary release titles such
as `Spectrum`, `Tracks` or `Frequency` are not excluded unless an explicit
analysis context is present. Covers/fronts, back covers, booklets, packaging,
discs, labels and matrices receive separate purposes. Explicit `artist`/`band`
names and numbered band conventions such as `Band 02.jpg` are portraits, while
substrings like `Bandicoot`, `band live` or bare numbered files in a directory
are not guessed. A logo never satisfies a missing portrait. Unknown valid
imagery is retained as additional artwork only when its owner is unambiguous.

During **manual and automatic ingestion**, Melodee resolves existing active
owners read-only before the audio pipeline can reject every Track. If source
description rejects a malformed sidecar, an oversized sidecar, an entry bound or
incomplete metadata, a bounded directory-name/audio-tag fallback still attempts
the same owner-scoped recovery before the source rejection is reported. The
source rejection, audio outcome, reviews, receipts and cleanup eligibility stay
unchanged. Valid missing
covers and Artist portraits are published even when zero Tracks are accepted
(ART-09). The audio disposition, reviews, receipts and cleanup eligibility are
not changed. A confirmed compilation with the system Artist still recovers its
Release cover without attaching guessed Artist imagery. The recovery never
creates an Artist or Release, never imports a technical image and never depends
on a consumed inbound folder still existing. A bounded embedded-front extraction
from the source audio files also runs when no usable file cover is found and
outranks a local thumbnail fallback, so an early audio exit can still contribute
a verified cover. Recovery stays inside the
discovered Release root: only conventional artwork subdirectories are entered
(short `art`/`band`/`cd` markers must match whole words),
unrelated nested Release directories are ignored, and expressly approved cover
roots contribute only their direct image children. A bounded retry does not
create duplicate revisions.

Local defaults are 300×300 minimum on both edges. Remote Release covers and
Artist portraits default to 600×600; Artist logos use a separate 300×300 floor.
Decoded pixels, never delivery thumbnails or upscaled images, are checked.
Local and each remote purpose/origin floor are configurable:
`MELODEE_ARTWORK_LOCAL_MIN_WIDTH/HEIGHT`,
`MELODEE_ARTWORK_REMOTE_RELEASE_MIN_WIDTH/HEIGHT/ASPECT_PERCENT`,
`MELODEE_ARTWORK_REMOTE_ARTIST_PORTRAIT_MIN_WIDTH/HEIGHT/ASPECT_PERCENT`, and
`MELODEE_ARTWORK_REMOTE_ARTIST_LOGO_MIN_WIDTH/HEIGHT/ASPECT_PERCENT`. Aspect
values are percentages of allowed deviation from square (118 means up to a
1.18 ratio); the defaults are 118 for Release fronts, 160 for portraits and 300
for logos.

The Admin UI **Artwork providers** panel on the Schedules page shows the
effective mode, credential configuration, readiness, sanitized reason and
configured request/nightly limits from `GET /api/v1/admin/artwork-providers`.
Each processed target retains a durable per-provider attempt history with the
outcome, reason code and retry delay, including credential, budget and cached
no-match blocks. Attempt rows are kept with the target receipt for 90 days and
then removed by operational retention; they also cascade when the target is
deleted. A failed attempt write is logged rather than silently dropped.

## Provider configuration

External providers are **disabled by default**. A fully local deployment needs
no credentials and makes zero provider calls. Provider work runs in the worker;
explicit alternatives search may query any enabled provider within budget; it
is the one operator-requested exception. Ingestion, page reads and playback
never wait on a provider.

| Variable | Meaning |
| --- | --- |
| `MELODEE_ARTWORK_PROVIDERS` | Ordered `provider:mode` list, e.g. `musicbrainz:automatic,cover_art_archive:automatic,cover_art_archive_group:automatic,fanart:automatic,theaudiodb:automatic,wikimedia:automatic,wikidata:automatic`. Modes are `automatic`, `review_required` or `disabled`. Repeated ids keep the last entry. |
| `MELODEE_ARTWORK_FANART_API_KEY` | fanart.tv API key. Missing credential is reported separately from no-match. |
| `MELODEE_ARTWORK_THEAUDIODB_API_KEY` | TheAudioDB API key. |
| `MELODEE_ARTWORK_BRAVE_API_KEY` | Brave Image Search credential for explicit review-only alternatives; a configured request allowance is required. |
| `MELODEE_ARTWORK_PROVIDER_DAILY_REQUESTS` | Shared daily request cap per provider (default `0` = unlimited; positive integer up to `100000` enforces a per-provider daily cap). |
| `MELODEE_ARTWORK_BRAVE_DAILY_REQUESTS` | Brave-specific daily request cap (default 0 = no paid calls). |
| `MELODEE_ARTWORK_BRAVE_COST_MICROS` | Configured per-request cost used by the spending counter and optional spend cap. |
| `MELODEE_ARTWORK_PROVIDER_MAX_SPEND_MICROS` | Daily per-provider spending cap in micros (default 0 = unlimited). Once the next request would exceed it, further provider requests defer. |
| `MELODEE_ARTWORK_ARTIST_COALESCE_SECONDS` | Delay before queued Artist portrait provider work becomes eligible, allowing the rest of an import to supply a local photo (0–3600, default 0). |
| `MELODEE_ARTWORK_MAX_BYTES` | Maximum source image bytes for artwork uploads, account avatars and fetched provider images (1–536870912, default 52428800 = 50 MiB). Also forwarded to the bundled edge's API request bound. |
| `MELODEE_ARTWORK_MAX_CANDIDATES` | Candidate downloads per provider per owner (1–10, default 3). |
| `MELODEE_ARTWORK_PROVIDER_TIMEOUT_SECS` | Per-request timeout (1–60, default 15). |
| `MELODEE_ARTWORK_PROVIDER_CONCURRENCY` | Maximum concurrent requests per provider in one worker process (1–32, default 1). |
| `MELODEE_ARTWORK_REMOTE_RELEASE_PREFERRED_WIDTH`, `MELODEE_ARTWORK_REMOTE_RELEASE_PREFERRED_HEIGHT`, `MELODEE_ARTWORK_REMOTE_ARTIST_PORTRAIT_PREFERRED_WIDTH`, `MELODEE_ARTWORK_REMOTE_ARTIST_PORTRAIT_PREFERRED_HEIGHT` | Preferred dimensions used to rank provider candidates (defaults 1200×1200 Release, 1000×1000 Artist portrait). |
| `MELODEE_ARTWORK_NIGHTLY_OWNERS` | Combined nightly owner admissions (1–10000, default 1000). |
| `MELODEE_ARTWORK_NIGHTLY_MINUTE` | Server-local minute-of-day for the nightly sweep (default 180 = 03:00). |
| `MELODEE_ARTWORK_NIGHTLY_MAX_MINUTES` | Maximum nightly worker-run admission time before remaining pending targets are deferred (1–120, default 120). |
| `MELODEE_ARTWORK_PROVIDER_HOSTS` | Optional outbound host restriction shared with provider adapters; manual artwork URL fetch uses the same optional restriction. Without this allowlist, automatic candidate downloads stay on the provider's own destination hosts. |

Provider adapters require typed identifiers: MusicBrainz Release id for Cover
Art Archive, Release Group id for fanart.tv and TheAudioDB album lookups,
MusicBrainz Artist id for fanart.tv/TheAudioDB Artist lookups, and a verified
Wikidata id linked to Wikimedia Commons for the Commons portrait adapter. A
name alone is not an identity proof.

`musicbrainz` is an optional bounded identity resolver, not an image provider.
When configured, a missing Release identity is resolved only from an exact
normalized title and Artist match, compatible Release Group classification and
the complete local Track sequence; a reissue date alone neither confirms nor
invalidates a match. Missing Artist identity requires at least two distinct
Releases that independently corroborate the same Artist MBID. Ambiguity,
multiple candidates or fewer than two corroborating Releases remains unresolved
and needs review. Resolved evidence is stored as a *proposed* row with a
metadata fingerprint and 24-hour expiry, plus release/artist ids and a Wikidata
link when available. It is never written to the accepted canonical identifier
tables and never changes catalog metadata. Publication provenance records the
resolver evidence. The owner panel shows the proposed evidence, identifiers
and expiry under **Identity evidence** when present; this is read-only and marked
as proposed, not accepted. `musicbrainz:automatic` permits worker resolution;
`musicbrainz:review_required` permits it only for explicit review searches.
Source-provided MusicBrainz ids from `melodee-metadata.json`
(`musicbrainzReleaseId`, `musicbrainzArtistId`, `musicbrainzReleaseGroupId`) or
embedded MBID tags are preserved as proposed, expiring evidence. They are not
returned from the identity cache until corroborated through MusicBrainz, so they
do not drive provider lookups while the resolver is disabled. They are never
written to the accepted canonical identifier tables; malformed, unrelated or
unsupported values are ignored safely. For ART-09 owner lookup, accepted
MusicBrainz ids and Artist/Release aliases are consulted before falling back to
name-only resolution. A Release Group resolved from an accepted Release id may
supply fallback art after the exact-release lookup misses; a cached group must
reference that accepted Release id before reuse. MusicBrainz requests honor the shared daily request
cap and a one-request-per-second slot reservation shared across workers.
Thumbnails are used only as a last-resort primary when no full-resolution front exists and are never retained as additional images beside a real front. Provider JSON and candidate fetches consult the shared host circuit; a rejected
credential creates a one-hour provider-wide block so other owners do not retry
the same bad credential. The provider-status response reports that block.
Wikimedia Commons candidates require a recognized free license and carry the
per-file license and attribution in provenance.

Every provider search and each candidate image download count against the
shared daily request budget. A numeric `Retry-After` on rate-limit or 5xx
responses is preserved as the target retry delay (bounded to 24 hours). Provider failures and transient transport failures are not reported as a complete
no-match; they defer or need review and write bounded transient cache decisions.
Conclusive no-match cache entries start at seven days and escalate to thirty days
for a repeated miss on the same evidence key. The provider manager stops at the first qualified
publication, validates each candidate through the artwork decode/derivative
pipeline, skips known
image-identity exclusions, applies owner locks and expected revisions, and
respects budgets and cancellation. A candidate image download may also carry a provider retry delay; the target is
deferred to that time instead of immediately trying another candidate. Pending targets from multiple batches remain visible; target claiming enforces
one running lookup per owner and purpose with a running-target uniqueness rule
and a short claim-time advisory lock, so a second target waits without being
dropped and no transaction is held across provider calls. Explicit replacement
targets are claimed before automatic fills. Nightly admission skips locked, already-pending and — when the MusicBrainz
resolver is disabled — conclusive no-match owners whose evidence key matches the
current provider configuration. Deferred and needs-review evidence is rechecked,
and a changed evidence key remains eligible for reconsideration. Legacy primary rows are classified to their owner's conventional primary
purpose; legacy additional rows remain `unknown`. Artwork search permits a
second concurrent worker so an interactive request can run alongside the nightly
sweep. Review-alternative selection rechecks the identity evidence used by the review
search and records a reversible `incorrect` exclusion for the replaced image.
Review-only selection rejects owner/purpose
pairs the durable search path does not allow. ART-09 missing checks require the
owner's required primary purpose, and embedded covers honor the configured local
minimum. Publication rechecks the owner lock, expected
revision, worker attempt lease and current unexpired identity evidence under the
same owner-lock transaction; stale attempts or changed evidence reclaim staged
files. A provider failure is safe to fall through;
no later provider is called after a successful publication. Only JPEG and PNG
responses are accepted; a mislabeled WebP/GIF body is rejected rather than
relabelled as JPEG. Failed targets with a retry delay return to the durable
queue up to three attempts before becoming terminal, and intermediate retries
do not inflate committed failure totals. When a target is waiting for its retry
time, the completed batch schedules a durable follow-up job at that next-attempt
time. Conclusive no-match cache entries are
written only for providers that actually returned a conclusive no-match. An
explicit manual request bypasses the negative lookup cache; other requests
still benefit from it.

Review-only mode (`provider:review_required`) never publishes automatically.
Brave is always review-only and cannot be configured for automatic mode. Its
explicit alternatives search requires `MELODEE_ARTWORK_BRAVE_API_KEY` and a
non-zero `MELODEE_ARTWORK_BRAVE_DAILY_REQUESTS` allowance; spending counters use
the configured cost value. Other adapters may also be placed in review mode.
Rights and attribution are shown from the provider result and must be checked by
the operator before selection. The review request is a worker job; the HTTP API
only queues and polls it. Results are transient and disappear on restart or
expiry; reload the search if they have expired.

## Security and privacy

- Provider credentials remain server-side and are redacted from configuration
  and logs.
- **Manual Provider Artwork URL** fetching keeps its no-redirect behavior and
  public-HTTPS/SSRF checks. Provider adapters use a separate bounded redirect
  policy for required provider destinations; every hop revalidates scheme,
  credentials, host allowlist, resolution and public destination, and custom
  headers are not forwarded across origins.
- Only necessary typed identity, provider/image ids, dimensions, attribution,
  digest/fingerprint and bounded decision evidence are stored. Raw provider
  responses and image bytes never enter PostgreSQL.
- Browser mutations require the normal session, `admin_catalog` capability,
  same-origin and CSRF checks. The preview operation makes no data changes.
- A bulk submission keeps stale expected revisions as skipped batch targets
  (`artwork.target.changed`) and continues with the remaining targets instead of
  failing the whole request.

## Recovery and rollback

To stop external work, remove the provider ids from `MELODEE_ARTWORK_PROVIDERS`
or set their modes to `disabled`; existing artwork remains. To pause unattended
sweeps, disable the **Find missing artwork** schedule in Operations → Schedules.
Manual upload, URL fetch, restore and local ingestion continue to work. Pausing
or disabling discovery does not remove artwork, exclusions, locks, history or
the additive schema.

If a provider is misconfigured, inspect `GET /api/v1/admin/artwork-providers`
or Admin UI Operations → Schedules → **Find missing artwork** for mode,
credential readiness, reason and effective limits. Provider fixtures and unit
tests prove adapter parsing and the fallback workflow; they do not prove a live
service's current terms, quota or ground-truth match quality. Qualify a real
provider with a small reviewed sample before enabling automatic use.

## Current limitations

Review-only results are held only in the API process memory. They are not
available across processes or after a restart and expire after 30 minutes.
This is deliberate: no restricted search result or image is persisted simply
because a provider returned it. No scraping or direct Google/Bing/Amazon adapter
is provided. Visual-equivalence decisions use the stored digest and compact
visual fingerprint; they are conservative and require operator review when
uncertain. Identity resolution without an accepted typed MusicBrainz/Wikidata
identifier remains a manual/review decision rather than a name-only guess.
