# D4 notifications and job-control evidence (candidate 1.8.0)

**Date:** 2026-11-30 (America/Chicago)
**Scope:** in-app notifications, subscriptions, severity/event filtering,
aggregation/deduplication, email/Telegram delivery status, recovery notices and the
background-job control audit. Disposable verification only; no real external
message was sent.

## Implemented

| Area | Delivered |
|---|---|
| Event model | `notification_event` retains sanitized scalar events; event kinds are a closed registry of 13 values |
| Subscriptions | `notification_subscription` + normalized `notification_subscription_event`; per-account in-app/email/Telegram channel, minimum severity and optional allowlist; at most one per channel |
| Fanout | `notify::publish` inserts the global Telegram row only when configured, fans out to active accounts, filters severity/allowlist, and stores per-channel delivery rows |
| Deduplication/aggregation | Unique `(dedupe_key, channel, recipient)` index; a repeat increments `occurrences`, refreshes the summary and clears `read_at` |
| In-app | `GET /api/v1/notifications`, `PUT /{id}/read`, `PUT /read-all`; newest-first bounded pages, `unreadOnly` |
| Email | Verified-contact address capture, queued delivery through the configured SMTP relay (10/tick, 30/min), bounded retry, explicit `channel_unconfigured`/`no_verified_contact` failures |
| Telegram | Existing bounded worker retained (20/tick, per-minute cap, retry/backoff) and restricted to the global channel |
| Recovery | Worker start returns interrupted `sending` rows to `queued` and publishes an aggregated daily `notifications.recovered` warning |
| Admin status | `GET /api/v1/admin/notifications` now exposes channel and occurrence count |
| Job audit | Every `JobKind` has a persistent control row with positive timeout/attempts/batch bounds, a non-negative concurrency cap and a schedulable kind |

## Verified behavior

`tests/api_v1.rs::notifications_support_subscriptions_inbox_aggregation_and_channel_status`:

* empty inbox; subscription schema validation rejects unknown channels;
* an admin `test` event fans out to a subscribed in-app recipient exactly once;
* deduplicated publishes produce one row with `occurrences = 2`, and a new
  occurrence after reading clears `readAtMillis`;
* `read-all` updates only the unread row; a second read returns `404`;
* `minimumSeverity = critical` suppresses a warning; an allowlist suppresses an
  unlisted critical event; an allowed critical event is delivered;
* an email subscription without a verified contact records
  `no_verified_contact`; with a verified contact but no relay it records
  `channel_unconfigured`;
* an automation credential is refused (`403`) on the interactive notification
  surface.

`tests/database.rs::every_job_kind_has_persistent_controls_and_schedulable_bounds`:
all 9 `JobKind` variants have a control row, bounded values and are schedulable.

## Boundaries

* No real SMTP provider, Telegram bot or installed mobile app was contacted.
  Successful email/Telegram delivery and push behavior remain external.
* Telegram remains one operational chat; per-account Telegram routing is not
  claimed.
* Notification event retention has no automatic pruning yet; the bounded rows are
  operational metadata only and the retention packet remains in the master audit.
* Installed-app notification preferences beyond the API are a client concern.
