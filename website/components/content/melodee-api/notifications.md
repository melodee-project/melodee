---
title: "Notifications and operational channels"
sidebar_label: "Notifications"
slug: "/melodee-api/notifications/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-api" data-source-path="api">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/api">melodee-project/melodee</a> under <code>api/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>1.4.8</code>. License MIT. Status: implemented-and-automatically-verified candidate; not published, deployed or production-qualified. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

Operational notifications are **sanitized summaries**, never raw provider output,
credentials, private listener state or protected paths. Events are stored as scalar
evidence in PostgreSQL; delivery rows are bounded and retried; no binary payload is
stored.

## Channels

| Channel | Routing | Requirements |
|---|---|---|
| `in_app` | per account, listed at `GET /api/v1/notifications` | interactive session |
| `email` | per account, sent to the account's first **verified** contact | verified contact + configured SMTP relay |
| `telegram` | one configured operational chat (`MELODEE_TELEGRAM_*`) | bot token + chat id |

Webhooks, Discord and mobile push remain backlog and are not advertised.

## Subscriptions

`GET|PUT /api/v1/auth/notification-subscriptions` replaces the caller's complete
subscription set (interactive sessions only; automation credentials cannot manage
notifications). Each subscription is:

```json
{
  "channel": "in_app",
  "minimumSeverity": "warning",
  "enabled": true,
  "eventKinds": ["job.failure", "storage.capacity"]
}
```

* `minimumSeverity` filters `info` < `warning` < `critical`.
* An empty `eventKinds` list means every event; otherwise only listed kinds are
  delivered (at most 50, from the published event registry).
* At most one subscription per channel, three in total.
* Telegram is a single configured operational chat; per-account Telegram routing is
  not supported. Subscribing a channel does not bypass the global delay/rate limit.

Event kinds are published in `notify::EVENT_KINDS` and include `test`,
`job.failure`, ingestion/normalize failures, storage unavailability/capacity,
quarantine/review backlogs, provider circuit open/recovered, backup failure and
`notifications.recovered`.

## Inbox

* `GET /api/v1/notifications?limit=&unreadOnly=` — newest first, sanitized fields,
  occurrence count and read state.
* `PUT /api/v1/notifications/{id}/read` — one notification; `404` when unknown,
  already read or not the caller's.
* `PUT /api/v1/notifications/read-all` — returns the updated count.

Deduplicated events aggregate into one row per recipient/channel: the occurrence
count increases, the summary is refreshed and a re-occurrence clears the read state.

## Delivery semantics and recovery

* Deduplication uses the event dedupe key scoped to channel and recipient, so a
  retry or repeated failure does not flood the inbox.
* Telegram delivery reuses the bounded queue: 20 rows per tick, per-minute cap,
  transient retry with bounded backoff and `max_attempts`.
* Email queues at most 10 rows per tick, 30 sent per minute, the same bounded
  retry/backoff, and records `channel_unconfigured` or `no_verified_contact` as an
  explicit failure instead of silently dropping the notification.
* On worker start, interrupted `sending` rows return to `queued`; a
  `notifications.recovered` warning (aggregated per day) is published when any were
  recovered.
* `GET /api/v1/admin/notifications` exposes recent delivery rows (channel,
  occurrence count, state, attempts, last error class) to `operations.read`
  automation or the `admin_jobs` capability.

## Controlled testing

Tests never send real messages. The automated suite publishes events directly to a
disposable database, exercises subscription validation, severity/allowlist
filtering, aggregation, read state, truthful email failure classes and automation
denial. A controlled loopback SMTP relay can qualify successful email delivery
without contacting an external provider; a real Telegram bot, real SMTP provider
and installed app notifications remain external qualification.
