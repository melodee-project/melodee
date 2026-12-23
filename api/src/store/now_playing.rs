//! Live playback presence behind the Now Playing surfaces.
//!
//! This is not a play fact. `listening_event` remains the authoritative record of
//! qualified listening; a presence row only says that one account/device reported
//! starting or continuing a Track and has not reported stopping. The row is keyed
//! by account/device, is overwritten by the next playback on that device and is
//! treated as "likely playing" only while the remaining Track duration plus a
//! grace window has not elapsed. A Track whose preferred asset has no verified
//! duration is still reported: its window falls back to the observation instant
//! plus the grace period rather than hiding an otherwise live session.
//!
//! Presence is intentionally bounded operational state: no binary object, no
//! copied Catalog identity, no permanent retention obligation. Catalog deletion
//! cascades, and a retired Track never appears because the read joins the live
//! Track row.

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::StoreError;

/// Extra time after the expected end during which a Track is still reported.
///
/// Clients are not required to send a stop notification, and progress updates are
/// not guaranteed. Two minutes covers a final scrobble, a short seek and clock
/// skew without turning the surface into a recent-history list.
pub const LIKELY_PLAYING_GRACE_MS: i64 = 120_000;

/// Maximum number of presence rows returned by one read.
pub const MAX_LIST: u32 = 500;

/// Input for [`set`].
#[derive(Debug, Clone)]
pub struct NewPresence<'a> {
    /// Account public id.
    pub account: Uuid,
    /// Stable device identity (for example a compatibility credential public id).
    pub device_key: &'a str,
    /// Human-readable device label when the credential supplied one.
    pub device_label: Option<&'a str>,
    /// Client name reported by the protocol, when available.
    pub client_name: Option<&'a str>,
    /// Protocol that reported the playback.
    pub protocol: &'a str,
    /// Canonical Track public id.
    pub track: PublicId<kind::Track>,
    /// Client-generated occurrence identity for explicit native presence.
    ///
    /// `None` means the row was inferred from a stream or compatibility
    /// notification and therefore has no reliable occurrence identity.
    pub playback_id: Option<Uuid>,
    /// Cumulative listened milliseconds for this occurrence, when explicitly
    /// reported. `None` for inferred presence.
    pub played_ms: Option<i64>,
    /// Current playback position.
    pub position_ms: i64,
    /// Client-reported playback start.
    pub started_at: Timestamp,
    /// Last observation of this playback.
    pub last_seen_at: Timestamp,
    /// `playing` or `paused`.
    pub state: &'a str,
}

/// One live presence row joined to its display identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresenceItem {
    /// Account public id.
    pub account: PublicId<kind::Account>,
    /// Account display name.
    pub account_display_name: String,
    /// Stable device identity.
    pub device_key: String,
    /// Human-readable device label.
    pub device_label: Option<String>,
    /// Client name reported by the protocol.
    pub client_name: Option<String>,
    /// Playback protocol.
    pub protocol: String,
    /// Canonical Track public id.
    pub track: PublicId<kind::Track>,
    /// Track title.
    pub track_title: String,
    /// Primary Release Artist name.
    pub artist_name: Option<String>,
    /// Containing Release title.
    pub release_title: Option<String>,
    /// Playback start epoch milliseconds.
    pub started_at_ms: i64,
    /// Last observation epoch milliseconds.
    pub last_seen_at_ms: i64,
    /// Reported playback position.
    pub position_ms: i64,
    /// Verified preferred-asset duration, or `0` when the Track has none.
    pub duration_ms: i64,
    /// Explicit cumulative listened milliseconds, when reported.
    pub played_ms: Option<i64>,
    /// `playing` or `paused`.
    pub state: String,
}

/// The instant after which a presence row is no longer reported as playing.
///
/// The remaining duration is measured from the last observation, so a progress
/// update extends the window by exactly the remaining audio. A position past the
/// verified duration contributes no remaining time instead of creating a negative
/// interval.
#[must_use]
pub fn expected_end_ms(item: &PresenceItem, grace_ms: i64) -> i64 {
    let grace = grace_ms.max(0);
    // A Track without verified duration cannot advertise a remaining time. It
    // remains likely playing for the grace window after the last observation so
    // an operator can see the session instead of a silent empty list.
    if item.duration_ms <= 0 {
        return item.last_seen_at_ms.saturating_add(grace);
    }
    let duration = item.duration_ms;
    let position = item.position_ms.clamp(0, duration);
    item.last_seen_at_ms
        .saturating_add(duration.saturating_sub(position))
        .saturating_add(grace)
}

/// Whether a presence row is still likely playing at `now_ms`.
///
/// A paused row is not playing, and a Start instant more than a minute in the
/// future is treated as clock skew rather than an active session.
#[must_use]
pub fn is_likely_playing(item: &PresenceItem, now_ms: i64, grace_ms: i64) -> bool {
    item.state == "playing"
        && now_ms >= item.started_at_ms.saturating_sub(60_000)
        && now_ms < expected_end_ms(item, grace_ms)
}

type RawPresence = (
    Uuid,
    String,
    String,
    Option<String>,
    Option<String>,
    String,
    Uuid,
    String,
    Option<String>,
    Option<String>,
    i64,
    i64,
    i64,
    Option<i64>,
    String,
    Option<i64>,
);

fn row_to_item(row: RawPresence) -> PresenceItem {
    let (
        account,
        account_display_name,
        device_key,
        device_label,
        client_name,
        protocol,
        track,
        track_title,
        artist_name,
        release_title,
        started_at_ms,
        last_seen_at_ms,
        position_ms,
        duration_ms,
        state,
        played_ms,
    ) = row;
    PresenceItem {
        account: PublicId::from_uuid(account),
        account_display_name,
        device_key,
        device_label,
        client_name,
        protocol,
        track: PublicId::from_uuid(track),
        track_title,
        artist_name,
        release_title,
        started_at_ms,
        last_seen_at_ms,
        position_ms,
        duration_ms: duration_ms.unwrap_or(0),
        played_ms,
        state,
    }
}

/// Record or refresh one device's playback presence.
///
/// The account must be active and the Track must exist and not be retired. A
/// newer start on the same device replaces the previous Track; a progress update
/// keeps the original start instant while refreshing the position and last-seen
/// time.
/// Serialize presence mutations for one account and device.
///
/// The current row plus the short-lived tombstone table are the occurrence
/// authority. Serializing per device prevents two concurrent PUTs from both
/// deciding that their playback id is the new occurrence.
async fn lock_device(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    account: Uuid,
    device_key: &str,
) -> Result<(), StoreError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text || ':' || $2, 0))")
        .bind(account)
        .bind(device_key)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Drop tombstones whose retention window has elapsed for one device.
async fn prune_tombstones(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    account_id: i64,
    device_key: &str,
) -> Result<(), StoreError> {
    sqlx::query(
        "DELETE FROM playback_presence_tombstone \
         WHERE account_id = $1 AND device_key = $2 AND expires_at <= now()",
    )
    .bind(account_id)
    .bind(device_key)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Retain a completed occurrence identity long enough to reject delayed writes.
///
/// Replaced or cleared occurrences may still have a late progress/start or
/// stop request in flight. Ten minutes is judged longer than any realistic
/// delivery delay while remaining bounded operational state.
async fn remember_tombstone(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    account_id: i64,
    device_key: &str,
    playback_id: Uuid,
) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO playback_presence_tombstone \
         (account_id, device_key, playback_id, retired_at, expires_at) \
         VALUES ($1, $2, $3, now(), now() + interval '10 minutes') \
         ON CONFLICT (account_id, device_key, playback_id) DO UPDATE SET \
            expires_at = GREATEST(playback_presence_tombstone.expires_at, EXCLUDED.expires_at)",
    )
    .bind(account_id)
    .bind(device_key)
    .bind(playback_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Record or refresh one device's playback presence.
///
/// Inferred presence has no occurrence identity and behaves as before. Explicit
/// native presence carries a playback id and cumulative played milliseconds:
/// progress for the current occurrence updates it (played time is monotonic),
/// while a new id replaces the row and tombstones the previous id. A delayed
/// write for a tombstoned id is ignored. No state here creates a listening play.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for invalid state/protocol/fields and
/// [`StoreError::NotFound`] when the account or Track no longer exists.
#[allow(clippy::too_many_lines)] // one transaction explains the occurrence/stale-write rules
pub async fn set(pool: &PgPool, input: &NewPresence<'_>) -> Result<(), StoreError> {
    if !matches!(input.protocol, "native_api" | "opensubsonic" | "jellyfin") {
        return Err(StoreError::InvalidInput(
            "protocol must be native_api, opensubsonic or jellyfin".to_owned(),
        ));
    }
    if !matches!(input.state, "playing" | "paused") {
        return Err(StoreError::InvalidInput(
            "state must be playing or paused".to_owned(),
        ));
    }
    if input.position_ms < 0 {
        return Err(StoreError::InvalidInput(
            "position must not be negative".to_owned(),
        ));
    }
    if input.playback_id.is_some() != input.played_ms.is_some() {
        return Err(StoreError::InvalidInput(
            "playbackId and playedMs must be supplied together".to_owned(),
        ));
    }
    if input.played_ms.is_some_and(|value| value < 0) {
        return Err(StoreError::InvalidInput(
            "played milliseconds must not be negative".to_owned(),
        ));
    }
    let started_at = i64::try_from(input.started_at.as_millis())
        .map_err(|_| StoreError::InvalidInput("start exceeds the storage range".to_owned()))?;
    let last_seen_at = i64::try_from(input.last_seen_at.as_millis()).map_err(|_| {
        StoreError::InvalidInput("observation exceeds the storage range".to_owned())
    })?;
    if last_seen_at < started_at {
        return Err(StoreError::InvalidInput(
            "last observation precedes the playback start".to_owned(),
        ));
    }

    let mut tx = pool.begin().await?;
    lock_device(&mut tx, input.account, input.device_key).await?;
    let account_id: Option<i64> =
        sqlx::query_scalar("SELECT id FROM account WHERE public_id = $1 AND status = 'active'")
            .bind(input.account)
            .fetch_optional(&mut *tx)
            .await?;
    let Some(account_id) = account_id else {
        tx.rollback().await?;
        return Err(StoreError::NotFound);
    };
    let track_id: Option<i64> =
        sqlx::query_scalar("SELECT id FROM track WHERE public_id = $1 AND retired_at IS NULL")
            .bind(input.track.as_uuid())
            .fetch_optional(&mut *tx)
            .await?;
    let Some(track_id) = track_id else {
        tx.rollback().await?;
        return Err(StoreError::NotFound);
    };
    let current: Option<(Option<Uuid>, i64)> = sqlx::query_as(
        "SELECT playback_id, track_id FROM playback_presence \
         WHERE account_id = $1 AND device_key = $2 FOR UPDATE",
    )
    .bind(account_id)
    .bind(input.device_key)
    .fetch_optional(&mut *tx)
    .await?;
    prune_tombstones(&mut tx, account_id, input.device_key).await?;
    if let Some(playback_id) = input.playback_id {
        let blocked: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM playback_presence_tombstone \
             WHERE account_id = $1 AND device_key = $2 AND playback_id = $3 \
               AND expires_at > now())",
        )
        .bind(account_id)
        .bind(input.device_key)
        .bind(playback_id)
        .fetch_one(&mut *tx)
        .await?;
        if blocked {
            tx.commit().await?;
            return Ok(());
        }
    }
    if let Some((current_playback_id, current_track_id)) = current
        && input.playback_id.is_some()
        && current_playback_id == input.playback_id
        && current_track_id != track_id
    {
        // A progress update may not silently change the Track of an occurrence.
        tx.rollback().await?;
        return Ok(());
    }
    if let Some((Some(replaced_id), _)) = current
        && Some(replaced_id) != input.playback_id
    {
        remember_tombstone(&mut tx, account_id, input.device_key, replaced_id).await?;
    }

    sqlx::query(
        "INSERT INTO playback_presence \
         (account_id, device_key, device_label, client_name, protocol, track_id, \
          playback_id, played_ms, position_ms, started_at, last_seen_at, state, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, \
                 to_timestamp($10::bigint / 1000.0), to_timestamp($11::bigint / 1000.0), \
                 $12, now()) \
         ON CONFLICT (account_id, device_key) DO UPDATE SET \
            device_label = COALESCE(EXCLUDED.device_label, playback_presence.device_label), \
            client_name = COALESCE(EXCLUDED.client_name, playback_presence.client_name), \
            protocol = EXCLUDED.protocol, \
            track_id = EXCLUDED.track_id, \
            started_at = CASE \
                WHEN EXCLUDED.playback_id IS NOT NULL \
                 AND playback_presence.playback_id = EXCLUDED.playback_id \
                THEN playback_presence.started_at \
                WHEN EXCLUDED.playback_id IS NULL \
                 AND playback_presence.track_id = EXCLUDED.track_id \
                 AND (EXCLUDED.position_ms > 0 \
                      OR playback_presence.last_seen_at >= EXCLUDED.last_seen_at - interval '15 seconds') \
                THEN LEAST(playback_presence.started_at, EXCLUDED.started_at) \
                ELSE EXCLUDED.started_at END, \
            position_ms = CASE \
                WHEN EXCLUDED.playback_id IS NOT NULL \
                 AND playback_presence.playback_id = EXCLUDED.playback_id \
                THEN EXCLUDED.position_ms \
                WHEN EXCLUDED.playback_id IS NULL \
                 AND playback_presence.track_id = EXCLUDED.track_id \
                 AND EXCLUDED.position_ms = 0 \
                 AND playback_presence.position_ms > 0 \
                 AND playback_presence.last_seen_at >= EXCLUDED.last_seen_at - interval '15 seconds' \
                THEN playback_presence.position_ms \
                ELSE EXCLUDED.position_ms END, \
            last_seen_at = GREATEST(playback_presence.last_seen_at, EXCLUDED.last_seen_at), \
            state = EXCLUDED.state, \
            playback_id = EXCLUDED.playback_id, \
            played_ms = CASE \
                WHEN EXCLUDED.playback_id IS NOT NULL \
                 AND playback_presence.playback_id = EXCLUDED.playback_id \
                THEN GREATEST(COALESCE(playback_presence.played_ms, EXCLUDED.played_ms), EXCLUDED.played_ms) \
                ELSE EXCLUDED.played_ms END, \
            updated_at = now()",
    )
    .bind(account_id)
    .bind(input.device_key)
    .bind(input.device_label)
    .bind(input.client_name)
    .bind(input.protocol)
    .bind(track_id)
    .bind(input.playback_id)
    .bind(input.played_ms)
    .bind(input.position_ms)
    .bind(started_at)
    .bind(last_seen_at)
    .bind(input.state)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Remove a device's presence after an explicit stop.
///
/// Current occurrence id, when present, is tombstoned so a delayed progress/start
/// cannot resurrect the stopped playback. No play fact is created.
pub async fn clear(pool: &PgPool, account: Uuid, device_key: &str) -> Result<(), StoreError> {
    let mut tx = pool.begin().await?;
    lock_device(&mut tx, account, device_key).await?;
    let row: Option<(i64, Option<Uuid>)> = sqlx::query_as(
        "SELECT p.account_id, p.playback_id FROM playback_presence p \
         JOIN account a ON a.id = p.account_id \
         WHERE a.public_id = $1 AND p.device_key = $2 FOR UPDATE OF p",
    )
    .bind(account)
    .bind(device_key)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((account_id, playback_id)) = row {
        if let Some(playback_id) = playback_id {
            remember_tombstone(&mut tx, account_id, device_key, playback_id).await?;
        }
        sqlx::query("DELETE FROM playback_presence WHERE account_id = $1 AND device_key = $2")
            .bind(account_id)
            .bind(device_key)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Remove a device's presence only when it is still pointing at `track`.
///
/// Used by completion/skip play reports so a delayed report for a previous
/// Track never clears presence for the next Track that has already started.
/// The current occurrence id is tombstoned before deletion.
pub async fn clear_if_track(
    pool: &PgPool,
    account: Uuid,
    device_key: &str,
    track: PublicId<kind::Track>,
) -> Result<(), StoreError> {
    let mut tx = pool.begin().await?;
    lock_device(&mut tx, account, device_key).await?;
    let row: Option<(i64, Option<Uuid>)> = sqlx::query_as(
        "SELECT p.account_id, p.playback_id FROM playback_presence p \
         JOIN account a ON a.id = p.account_id \
         JOIN track t ON t.id = p.track_id \
         WHERE a.public_id = $1 AND p.device_key = $2 AND t.public_id = $3 \
         FOR UPDATE OF p",
    )
    .bind(account)
    .bind(device_key)
    .bind(track.as_uuid())
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((account_id, playback_id)) = row {
        if let Some(playback_id) = playback_id {
            remember_tombstone(&mut tx, account_id, device_key, playback_id).await?;
        }
        sqlx::query("DELETE FROM playback_presence WHERE account_id = $1 AND device_key = $2")
            .bind(account_id)
            .bind(device_key)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Clear presence only when the current occurrence id and Track both match.
///
/// Used by the explicit native DELETE operation. A delayed stop for a replaced
/// or already-cleared occurrence is ignored. The matched id is tombstoned.
pub async fn clear_occurrence(
    pool: &PgPool,
    account: Uuid,
    device_key: &str,
    track: PublicId<kind::Track>,
    playback_id: Uuid,
) -> Result<(), StoreError> {
    let mut tx = pool.begin().await?;
    lock_device(&mut tx, account, device_key).await?;
    let row: Option<(i64, Option<Uuid>)> = sqlx::query_as(
        "SELECT p.account_id, p.playback_id FROM playback_presence p \
         JOIN account a ON a.id = p.account_id \
         JOIN track t ON t.id = p.track_id \
         WHERE a.public_id = $1 AND p.device_key = $2 AND t.public_id = $3 \
           AND p.playback_id = $4 \
         FOR UPDATE OF p",
    )
    .bind(account)
    .bind(device_key)
    .bind(track.as_uuid())
    .bind(playback_id)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((account_id, matched)) = row {
        if let Some(matched) = matched {
            remember_tombstone(&mut tx, account_id, device_key, matched).await?;
        }
        sqlx::query("DELETE FROM playback_presence WHERE account_id = $1 AND device_key = $2")
            .bind(account_id)
            .bind(device_key)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Remove expired occurrence tombstones.
///
/// Called by the bounded retention job; the per-device write paths also prune
/// their own expired rows before evaluating stale writes.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn cleanup_tombstones(pool: &PgPool, now_ms: i64) -> Result<u64, StoreError> {
    let result = sqlx::query(
        "DELETE FROM playback_presence_tombstone \
         WHERE expires_at <= to_timestamp($1::bigint / 1000.0)",
    )
    .bind(now_ms)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

/// List presence rows that are still likely playing, newest observation first.
///
/// `account` restricts the read to one account for a protocol adapter; `None`
/// returns every account for the administrative surface. The result is bounded
/// and filtered by [`is_likely_playing`]; rows whose remaining duration has
/// elapsed are excluded rather than shown as stale.
pub async fn list(
    pool: &PgPool,
    account: Option<Uuid>,
    now_ms: i64,
    grace_ms: i64,
    limit: u32,
) -> Result<Vec<PresenceItem>, StoreError> {
    let limit = limit.clamp(1, MAX_LIST);
    let rows: Vec<RawPresence> = sqlx::query_as(
        "SELECT a.public_id, a.display_name, p.device_key, p.device_label, p.client_name, \
                p.protocol, t.public_id, t.title, ar.display_name, r.title, \
                (EXTRACT(EPOCH FROM p.started_at) * 1000)::bigint, \
                (EXTRACT(EPOCH FROM p.last_seen_at) * 1000)::bigint, \
                p.position_ms, m.duration_ms, p.state, p.played_ms \
         FROM playback_presence p \
         JOIN account a ON a.id = p.account_id \
         JOIN track t ON t.id = p.track_id \
         LEFT JOIN LATERAL ( \
             SELECT mbr.release_id FROM release_membership mbr \
             WHERE mbr.track_id = t.id \
             ORDER BY mbr.release_id, mbr.disc_number, mbr.position LIMIT 1 \
         ) mbr ON TRUE \
         LEFT JOIN release r ON r.id = mbr.release_id \
         LEFT JOIN artist ar ON ar.id = r.main_artist_id \
         LEFT JOIN media_asset m ON m.id = t.preferred_asset_id \
         WHERE t.retired_at IS NULL \
           AND p.state = 'playing' \
           AND ($1::uuid IS NULL OR a.public_id = $1) \
         ORDER BY p.last_seen_at DESC, p.device_key \
         LIMIT $2",
    )
    .bind(account)
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await?;
    let mut items: Vec<PresenceItem> = rows
        .into_iter()
        .map(row_to_item)
        .filter(|item| is_likely_playing(item, now_ms, grace_ms))
        .collect();
    items.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::{PresenceItem, expected_end_ms, is_likely_playing};
    use melodee_domain::public_id::{PublicId, kind};

    fn item(state: &str, position_ms: i64, duration_ms: i64) -> PresenceItem {
        PresenceItem {
            account: PublicId::<kind::Account>::generate(),
            account_display_name: "Listener".to_owned(),
            device_key: "device".to_owned(),
            device_label: None,
            client_name: None,
            protocol: "opensubsonic".to_owned(),
            track: PublicId::<kind::Track>::generate(),
            track_title: "Track".to_owned(),
            artist_name: None,
            release_title: None,
            started_at_ms: 1_000,
            last_seen_at_ms: 1_000,
            position_ms,
            duration_ms,
            played_ms: None,
            state: state.to_owned(),
        }
    }

    #[test]
    fn remaining_duration_and_grace_bound_the_window() {
        let mut value = item("playing", 0, 30_000);
        assert_eq!(expected_end_ms(&value, 2_000), 33_000);
        assert!(is_likely_playing(&value, 20_000, 2_000));
        assert!(!is_likely_playing(&value, 33_000, 2_000));

        // A later progress update extends the window by the remaining audio.
        value.position_ms = 20_000;
        value.last_seen_at_ms = 21_000;
        assert_eq!(expected_end_ms(&value, 2_000), 33_000);
        assert!(is_likely_playing(&value, 32_000, 2_000));
        assert!(!is_likely_playing(&value, 33_000, 2_000));
    }

    #[test]
    fn paused_and_invalid_positions_are_not_playing() {
        let paused = item("paused", 0, 30_000);
        assert!(!is_likely_playing(&paused, 2_000, 0));

        let mut past_end = item("playing", 60_000, 30_000);
        past_end.last_seen_at_ms = 1_000;
        assert!(!is_likely_playing(&past_end, 2_000, 0));
    }

    #[test]
    fn unknown_duration_falls_back_to_the_grace_window() {
        let value = item("playing", 0, 0);
        assert_eq!(expected_end_ms(&value, 120_000), 121_000);
        assert!(is_likely_playing(&value, 120_000, 120_000));
        assert!(!is_likely_playing(&value, 121_000, 120_000));
    }

    #[test]
    fn clock_skew_far_in_the_future_is_not_playing() {
        let mut future = item("playing", 0, 30_000);
        future.started_at_ms = 100_000;
        future.last_seen_at_ms = 100_000;
        assert!(!is_likely_playing(&future, 10_000, 0));
    }
}
