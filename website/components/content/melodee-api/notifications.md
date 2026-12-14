---
title: "Notifications and operational channels"
sidebar_label: "Notifications"
slug: "/melodee-api/notifications/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-api" data-source-path="api">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/api">melodee-project/melodee</a> under <code>api/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>1.10.0</code>. License MIT. Status: distribution 1.10.0 candidate; container image published to GHCR with a registry-confirmed pinned digest; not independently production-qualified or security-reviewed. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

Operational notifications are **sanitized summaries**, never raw provider output,
credentials, private listener state or protected paths. Events are stored as scalar
evidence in PostgreSQL; delivery rows are bounded and retried; no binary payload is
stored.

## Channels

| Channel | Routing | Requirements |
|---|---|---|
| `in_app` | per account, listed at `GET /api/v1/notifications` | interactive session, or an automation credential with `listener.read` (read) / `listener.write` (mark read) |
| `email` | per account, sent to the account's first **verified** contact | verified contact + configured SMTP relay |
| `telegram` | one configured operational chat (`MELODEE_TELEGRAM_*`) | bot token + chat id |

Webhooks, Discord and mobile push remain backlog and are not advertised.

## Subscriptions

`GET|PUT /api/v1/auth/notification-subscriptions` replaces the caller's complete
subscription set. Subscription management is **interactive-only**: it is under an
`/auth/` route and no automation scope reaches it. Reading and marking delivered
in-app items (`/api/v1/notifications*`) remains reachable by an interactive
session or an automation credential with `listener.read`/`listener.write`. Each
subscription is:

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

Administrators receive a default `in_app` subscription at `warning` severity.
Bootstrap creates it for the first administrator, migration `0102` backfills every
existing active administrator that has an administrative capability, and every
account created through an invitation receives one when the invitation is created
(including an invitee with no administrative capability). It is
a default, not a policy lock: the administrator may disable it or raise the
threshold. These per-account defaults do not alter the global Telegram chat.

Event kinds are published in `notify::EVENT_KINDS` and include `test`,
`job.failure`, ingestion/normalize failures, storage unavailability/capacity,
quarantine/review backlogs, provider circuit open/recovered, backup failure,
`notifications.recovered`, `security.auth_event` and
`security.capability_changed`. Authentication/session/credential and identity
changes publish `security.auth_event` at `warning`; replay detection, recovery and
administrator session revocation publish it at `critical`. Capability grant/revoke
publishes `security.capability_changed` at `warning`. Security notifications never
include passwords, tokens, token digests, contact addresses, protected-object
paths, listener state or other secret material.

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
