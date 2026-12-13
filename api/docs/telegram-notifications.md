# Telegram operational notifications

Telegram is implemented as a bounded PostgreSQL delivery queue plus a background
drain loop. Webhooks remain backlog.

## Configuration

- `MELODEE_TELEGRAM_BOT_TOKEN`
- `MELODEE_TELEGRAM_CHAT_ID`
- optional `MELODEE_TELEGRAM_API_BASE` (HTTPS, or loopback HTTP for controlled tests)
- optional `MELODEE_TELEGRAM_MIN_SEVERITY` (`info`, `warning`, `critical`)
- optional `MELODEE_TELEGRAM_EVENTS` comma allowlist
- optional `MELODEE_TELEGRAM_MAX_PER_MINUTE` (1–60, default 20)

When token or chat is absent, notifications are disabled. Tokens are never stored
in delivery rows, logs or API responses.

## Lifecycle

1. A sanitized event is inserted as `queued` with an optional dedupe key.
2. The worker claims due rows with `FOR UPDATE SKIP LOCKED` as `sending`.
3. `sendMessage` is called with a 10 s timeout, redirects disabled and a bounded
   response read.
4. Events outside the allowlist or below minimum severity → `suppressed`.
   Success → `sent`; transient failure → `queued` with bounded backoff; permanent
   failure or attempt exhaustion → `failed`. The per-minute sent ceiling applies
   backpressure without dropping queued rows.
5. On restart, interrupted `sending` rows are reset to `queued`.

Supported event kinds include job failure, ingestion completion/failure,
normalization failure, storage unavailable/capacity, quarantine summary, review
backlog, provider circuit open/recovered, backup failure, `security.auth_event`
and `security.capability_changed`. `job.failure` is
emitted by the worker. Queue rows are deduplicated by `dedupe_key`; the external
API cannot guarantee exactly-once delivery.

Telegram is one global operational chat. The per-account in-app/email defaults
(including the administrator warning subscription created by bootstrap,
migration 0102 and invitations) do not change the Telegram destination,
severity or event allowlist; those are controlled only by the global
`MELODEE_TELEGRAM_*` settings.

## Administration

`GET /api/v1/admin/notifications` lists bounded delivery state for administrators.
The in-app inbox is readable by an interactive session or an automation
credential with `listener.read`/`listener.write`; subscription management stays
interactive-only.

## Verification boundary

Fixture tests cover success, HTTP 429 retry, deduplication, persistence and
bounded response reads against a local mock. Live delivery requires owner-supplied
credentials and is **not** claimed.
