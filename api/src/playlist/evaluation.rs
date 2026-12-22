//! Shared bounded evaluation sessions used by native HTTP, CLI, snapshot export
//! and both compatibility adapters.
//!
//! Membership and order are materialized once per session; every page rechecks
//! ownership, source state, revision, expiry and the relevant privacy epoch. No
//! adapter implements MQL or starts a second independently shuffled sequence.

use std::time::Instant;

use base64::Engine;
use melodee_domain::public_id::{PublicId, kind};
use serde::{Deserialize, Serialize};

use super::authorization::{Actor, DefinitionAccess};
use super::definition::{self, DefinitionError, DefinitionInput};
use crate::mql::{self, Program};
use crate::store::StoreError;
use crate::store::playlist_evaluations::{
    self as store, EvaluationError, EvaluationHeader, EvaluationItem, EvaluationSource,
    NewEvaluation,
};
use crate::store::playlists::{self as playlists_store, ManagementScope, ResultPolicy};

/// Page size default.
pub const DEFAULT_PAGE_SIZE: u32 = 25;
/// Maximum page size.
pub const MAX_PAGE_SIZE: u32 = 100;
/// Whole-build budget in milliseconds.
const BUILD_BUDGET_MS: u128 = 5_000;

/// Stable session operation failure.
#[derive(Debug)]
pub enum SessionError {
    /// Not discoverable or not the caller's session.
    NotFound,
    /// Actor lacks the required live capability/scope.
    Forbidden,
    /// The definition is inactive for a saved evaluation.
    Inactive,
    /// The definition has no explicit bounded policy yet.
    PolicyRequired,
    /// Expected revision is stale.
    RevisionConflict,
    /// A session is still building.
    Building,
    /// A build failed.
    Failed,
    /// The session expired.
    Expired,
    /// A saved definition changed after the session was built.
    DefinitionChanged,
    /// Community consent/account status changed after the session was built.
    PrivacyChanged,
    /// A canonical identity changed under a frozen session.
    CatalogChanged,
    /// Live quota exhausted.
    Quota,
    /// Stored-header hard limit with nothing reclaimable.
    StorageBusy,
    /// Idempotency-key reuse with a different request.
    IdempotencyConflict,
    /// Automatic mode requested while autoplay is disabled.
    AutoplayDisabled,
    /// Cursor is malformed or foreign.
    InvalidCursor,
    /// SQL/build budget expired.
    Timeout,
    /// Invalid request value.
    Invalid(&'static str, String),
    /// MQL validation errors.
    Mql(Vec<mql::MqlError>),
    /// Persistence failure.
    Store(StoreError),
}

impl From<sqlx::Error> for SessionError {
    fn from(error: sqlx::Error) -> Self {
        Self::Store(StoreError::Database(error))
    }
}

impl From<StoreError> for SessionError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<EvaluationError> for SessionError {
    fn from(error: EvaluationError) -> Self {
        match error {
            EvaluationError::QuotaExceeded => Self::Quota,
            EvaluationError::StorageBusy => Self::StorageBusy,
            EvaluationError::IdempotencyConflict => Self::IdempotencyConflict,
            EvaluationError::NotFound => Self::NotFound,
            EvaluationError::Database(error) => Self::Store(StoreError::Database(error)),
        }
    }
}

impl From<DefinitionError> for SessionError {
    fn from(error: DefinitionError) -> Self {
        match error {
            DefinitionError::NotFound => Self::NotFound,
            DefinitionError::Forbidden => Self::Forbidden,
            DefinitionError::RevisionConflict => Self::RevisionConflict,
            DefinitionError::PolicyRequired => Self::PolicyRequired,
            DefinitionError::Inactive => Self::Inactive,
            DefinitionError::Mql(errors) => Self::Mql(errors),
            DefinitionError::Invalid { code, message } => Self::Invalid(code, message),
            DefinitionError::Store(store) => Self::Store(store),
        }
    }
}

/// One ordered page of a session.
#[derive(Debug, Clone)]
pub struct EvaluationPage {
    /// Header metadata.
    pub header: EvaluationHeader,
    /// Occurrences on this page.
    pub items: Vec<EvaluationItem>,
    /// Cursor for the next page.
    pub next_cursor: Option<String>,
}

/// A complete snapshot of one session.
#[derive(Debug, Clone)]
pub struct EvaluationSnapshot {
    /// Header metadata.
    pub header: EvaluationHeader,
    /// Every occurrence in order.
    pub items: Vec<EvaluationItem>,
}

/// Opened evaluation: header plus the first page.
#[derive(Debug, Clone)]
pub struct OpenedEvaluation {
    /// Header metadata.
    pub header: EvaluationHeader,
    /// First page items.
    pub items: Vec<EvaluationItem>,
    /// Cursor for the next page.
    pub next_cursor: Option<String>,
    /// Whether the reservation was an idempotent reuse.
    pub replayed: bool,
}

fn parse_mode(mode: Option<&str>) -> Result<&'static str, SessionError> {
    match mode.unwrap_or("explicit") {
        "explicit" => Ok("explicit"),
        "automatic" => Ok("automatic"),
        other => Err(SessionError::Invalid(
            "invalid_mode",
            format!("mode must be explicit or automatic, not {other:?}"),
        )),
    }
}

fn bounded_page_size(page_size: Option<u32>) -> Result<u32, SessionError> {
    let max_size = crate::http::api::max_page_size();
    let page_size = page_size.unwrap_or_else(crate::http::api::default_page_size);
    if !(1..=max_size).contains(&page_size) {
        return Err(SessionError::Invalid(
            "invalid_page_size",
            format!("pageSize must be 1-{max_size}"),
        ));
    }
    Ok(page_size)
}

fn seed() -> String {
    use std::fmt::Write as _;
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("OS entropy");
    let mut hex = String::with_capacity(32);
    for byte in bytes {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

fn sha256_hex(value: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(value);
    let mut hex = String::with_capacity(64);
    for byte in hasher.finalize() {
        use core::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DigestInput<'a> {
    scope: Option<&'a str>,
    playlist_id: Option<String>,
    revision: Option<i64>,
    mode: &'a str,
    order: &'a str,
    max_tracks: i32,
    title: Option<&'a str>,
    description: Option<&'a str>,
    visibility: Option<&'a str>,
    mql_version: Option<&'a str>,
    mql_query: Option<&'a str>,
    idempotency_key: Option<&'a str>,
}

fn request_digest(
    scope: Option<&str>,
    playlist: Option<&PublicId<kind::Playlist>>,
    revision: Option<i64>,
    mode: &str,
    policy: ResultPolicy,
    input: Option<&DefinitionInput>,
    idempotency_key: Option<&str>,
) -> String {
    let value = DigestInput {
        scope,
        playlist_id: playlist.map(|id| id.to_hyphenated()),
        revision,
        mode,
        order: policy.order.as_str(),
        max_tracks: policy.max_tracks,
        title: input.map(|input| input.title.as_str()),
        description: input.and_then(|input| input.description.as_deref()),
        visibility: input.map(|input| match input.visibility {
            crate::store::playlists::Visibility::Private => "private",
            crate::store::playlists::Visibility::Public => "public",
        }),
        mql_version: input.map(|input| input.mql_version.as_str()),
        mql_query: input.map(|input| input.mql_query.as_str()),
        idempotency_key,
    };
    let bytes = serde_json::to_vec(&value).expect("digest input serializes");
    sha256_hex(&bytes)
}

/// Whether a program depends on community membership.
fn needs_community(program: &Program) -> bool {
    mql::dependency_profile(program).0.contains(&"community")
}

/// Begin a saved bounded evaluation for the current listener.
///
/// # Errors
/// Returns authority, policy, quota, timeout or persistence failures.
#[allow(clippy::too_many_arguments)] // explicit request contract
#[allow(clippy::too_many_lines)]
pub async fn begin_saved(
    pool: &sqlx::PgPool,
    actor: &Actor,
    now_ms: i64,
    playlist: PublicId<kind::Playlist>,
    revision: i64,
    mode: Option<&str>,
    page_size: Option<u32>,
    idempotency_key: Option<&str>,
) -> Result<OpenedEvaluation, SessionError> {
    let mode = parse_mode(mode)?;
    let page_size = bounded_page_size(page_size)?;
    let resolved = definition::read(pool, actor, playlist).await?;
    if resolved.access != DefinitionAccess::Manage && resolved.access != DefinitionAccess::ReadOnly
    {
        return Err(SessionError::NotFound);
    }
    if !resolved.permissions.can_evaluate {
        if !resolved.summary.is_active {
            return Err(SessionError::Inactive);
        }
        if resolved.summary.result_policy.is_none() {
            return Err(SessionError::PolicyRequired);
        }
    }
    if resolved.summary.revision != revision {
        return Err(SessionError::RevisionConflict);
    }
    if !resolved.summary.is_active {
        return Err(SessionError::Inactive);
    }
    let policy = resolved
        .summary
        .result_policy
        .ok_or(SessionError::PolicyRequired)?;
    let query = resolved
        .summary
        .mql_query
        .clone()
        .ok_or(SessionError::PolicyRequired)?;
    let program = mql::parse(&query).map_err(SessionError::Mql)?;
    if mode == "automatic" {
        let preference = crate::store::listener::preferences(pool, actor.account.as_uuid())
            .await
            .map_err(SessionError::Store)?;
        if !preference.autoplay_enabled {
            return Err(SessionError::AutoplayDisabled);
        }
    }
    let internal = playlists_store::internal_id(pool, playlist)
        .await?
        .ok_or(SessionError::NotFound)?;
    let privacy_epoch = if needs_community(&program) {
        Some(crate::store::community_sharing::privacy_epoch(pool).await?)
    } else {
        None
    };
    let digest = request_digest(
        None,
        Some(&playlist),
        Some(revision),
        mode,
        policy,
        None,
        idempotency_key,
    );
    let (header, replayed) = store::reserve(
        pool,
        &NewEvaluation {
            account_key: actor.account_key,
            source: EvaluationSource::Saved {
                playlist_id: internal,
                revision,
            },
            policy,
            selection_mode: mode.to_owned(),
            privacy_epoch,
            request_digest: digest,
            idempotency_key: idempotency_key.map(str::to_owned),
            random_seed: (policy.order == playlists_store::ResultOrder::Random).then(seed),
        },
        now_ms,
    )
    .await?;
    if replayed {
        let page = read_ready_page(pool, actor, &header, page_size, None, now_ms).await?;
        return Ok(OpenedEvaluation {
            header: page.header,
            items: page.items,
            next_cursor: page.next_cursor,
            replayed: true,
        });
    }
    build(
        pool,
        actor,
        &header,
        &program,
        Some((playlist, internal, revision)),
        now_ms,
    )
    .await?;
    let header = store::fetch(pool, header.public_id)
        .await?
        .ok_or(SessionError::NotFound)?;
    let page = read_ready_page(pool, actor, &header, page_size, None, now_ms).await?;
    Ok(OpenedEvaluation {
        header: page.header,
        items: page.items,
        next_cursor: page.next_cursor,
        replayed: false,
    })
}

/// Evaluate an unsaved draft under the actor's management authority.
///
/// # Errors
/// Returns validation, authority, quota, timeout or persistence failures.
#[allow(clippy::too_many_arguments)] // explicit request contract
pub async fn begin_draft(
    pool: &sqlx::PgPool,
    actor: &Actor,
    now_ms: i64,
    scope: ManagementScope,
    input: &DefinitionInput,
    mode: Option<&str>,
    page_size: Option<u32>,
    idempotency_key: Option<&str>,
) -> Result<OpenedEvaluation, SessionError> {
    let mode = parse_mode(mode)?;
    let page_size = bounded_page_size(page_size)?;
    if scope == ManagementScope::Catalog
        && !(actor.admin_catalog && actor.scope_allows("catalog.admin.read"))
    {
        return Err(SessionError::Forbidden);
    }
    let validation = definition::validate_definition(input)?;
    if mode == "automatic" {
        let preference = crate::store::listener::preferences(pool, actor.account.as_uuid())
            .await
            .map_err(SessionError::Store)?;
        if !preference.autoplay_enabled {
            return Err(SessionError::AutoplayDisabled);
        }
    }
    let privacy_epoch = if needs_community(&validation.program) {
        Some(crate::store::community_sharing::privacy_epoch(pool).await?)
    } else {
        None
    };
    let digest = request_digest(
        Some(scope.as_str()),
        None,
        None,
        mode,
        input.result_policy,
        Some(input),
        idempotency_key,
    );
    let (header, replayed) = store::reserve(
        pool,
        &NewEvaluation {
            account_key: actor.account_key,
            source: EvaluationSource::Draft {
                digest: digest.clone(),
                scope: scope.as_str().to_owned(),
            },
            policy: input.result_policy,
            selection_mode: mode.to_owned(),
            privacy_epoch,
            request_digest: digest,
            idempotency_key: idempotency_key.map(str::to_owned),
            random_seed: (input.result_policy.order == playlists_store::ResultOrder::Random)
                .then(seed),
        },
        now_ms,
    )
    .await?;
    if replayed {
        let page = read_ready_page(pool, actor, &header, page_size, None, now_ms).await?;
        return Ok(OpenedEvaluation {
            header: page.header,
            items: page.items,
            next_cursor: page.next_cursor,
            replayed: true,
        });
    }
    build(pool, actor, &header, &validation.program, None, now_ms).await?;
    let header = store::fetch(pool, header.public_id)
        .await?
        .ok_or(SessionError::NotFound)?;
    let page = read_ready_page(pool, actor, &header, page_size, None, now_ms).await?;
    Ok(OpenedEvaluation {
        header: page.header,
        items: page.items,
        next_cursor: page.next_cursor,
        replayed: false,
    })
}

type CandidateRow = (sqlx::types::Uuid, String, Option<i64>, String, i64);

#[allow(clippy::too_many_lines)]
async fn build(
    pool: &sqlx::PgPool,
    actor: &Actor,
    header: &EvaluationHeader,
    program: &Program,
    saved: Option<(PublicId<kind::Playlist>, i64, i64)>,
    now_ms: i64,
) -> Result<(), SessionError> {
    let started = Instant::now();
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
        .execute(&mut *tx)
        .await?;
    // Lock order: privacy epoch (shared), saved playlist (shared), header (update).
    if header.privacy_epoch.is_some() {
        sqlx::query("SELECT revision FROM playlist_privacy_epoch WHERE id = 1 FOR SHARE")
            .execute(&mut *tx)
            .await?;
    }
    if let Some((_, internal, revision)) = saved {
        let current: Option<(bool, i64, Option<String>)> = sqlx::query_as(
            "SELECT is_active, revision, NULL::text FROM playlist \
             WHERE id = $1 AND retired_at IS NULL FOR SHARE",
        )
        .bind(internal)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((is_active, current_revision, _)) = current else {
            return Err(SessionError::NotFound);
        };
        if !is_active {
            return Err(SessionError::Inactive);
        }
        if current_revision != revision {
            return Err(SessionError::DefinitionChanged);
        }
    }
    let row: Option<(String, Option<String>, bool)> = sqlx::query_as(
        "SELECT state, invalidated_reason, \
                (expires_at > to_timestamp($2::bigint / 1000.0)) \
         FROM playlist_evaluation WHERE id = $1 FOR UPDATE",
    )
    .bind(header.id)
    .bind(now_ms)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((state, invalidated, unexpired)) = row else {
        return Err(SessionError::NotFound);
    };
    if invalidated.is_some() {
        return Err(SessionError::DefinitionChanged);
    }
    if !unexpired {
        return Err(SessionError::Expired);
    }
    if state != "building" {
        // Another request already completed the build; reuse it.
        tx.commit().await?;
        return Ok(());
    }
    sqlx::query("SET LOCAL statement_timeout = '3000ms'")
        .execute(&mut *tx)
        .await?;
    let automatic = header.selection_mode == "automatic";
    let policy = ResultPolicy {
        order: header.order,
        max_tracks: header.max_tracks,
    };
    let compiled = mql::plan_bounded(program, &policy, header.random_seed.as_deref(), automatic);
    let mut query = sqlx::query_as::<_, CandidateRow>(sqlx::AssertSqlSafe(compiled.sql));
    query = query
        .bind(actor.account_key)
        .bind(actor.account.as_uuid().to_string());
    for value in compiled.params {
        query = match value {
            mql::BindValue::Int(number) => query.bind(number),
            mql::BindValue::Text(text) => query.bind(text),
            mql::BindValue::Bool(flag) => query.bind(flag),
            mql::BindValue::TextList(list) => query.bind(list),
            mql::BindValue::IntList(list) => query.bind(list),
            mql::BindValue::BoolList(list) => query.bind(list),
        };
    }
    let rows = match query.fetch_all(&mut *tx).await {
        Ok(rows) => rows,
        Err(error) => {
            tx.rollback().await.ok();
            let _ = store::mark_failed(pool, header.id, "evaluation_timeout").await;
            if is_statement_timeout(&error) {
                return Err(SessionError::Timeout);
            }
            return Err(SessionError::Store(StoreError::Database(error)));
        }
    };
    if started.elapsed().as_millis() > BUILD_BUDGET_MS {
        tx.rollback().await.ok();
        let _ = store::mark_failed(pool, header.id, "evaluation_timeout").await;
        return Err(SessionError::Timeout);
    }
    let cap = usize::try_from(header.max_tracks).unwrap_or(0);
    let has_more = rows.len() > cap;
    let mut items = Vec::with_capacity(rows.len().min(cap));
    let mut known = 0i64;
    let mut unknown = 0i32;
    for (public_id, title, duration, _title_key, _id) in rows.into_iter().take(cap) {
        if let Some(duration) = duration {
            known = known.saturating_add(duration);
        } else {
            unknown = unknown.saturating_add(1);
        }
        items.push((
            PublicId::<kind::Track>::from_uuid(public_id),
            title,
            duration,
        ));
    }
    store::mark_ready_tx(&mut tx, header.id, &items, has_more, known, unknown, now_ms).await?;
    tx.commit().await?;
    Ok(())
}

fn is_statement_timeout(error: &sqlx::Error) -> bool {
    let Some(database) = error.as_database_error() else {
        return false;
    };
    database.code().is_some_and(|code| code == "57014")
        || database
            .message()
            .to_ascii_lowercase()
            .contains("statement timeout")
}

/// Read one page of a session after revalidating every current condition.
///
/// # Errors
/// Returns invalidation, expiry, authority or persistence failures.
#[allow(clippy::too_many_arguments)] // explicit paging contract
pub async fn read_page(
    pool: &sqlx::PgPool,
    actor: &Actor,
    now_ms: i64,
    evaluation: PublicId<kind::PlaylistEvaluation>,
    page_size: Option<u32>,
    cursor: Option<&str>,
) -> Result<EvaluationPage, SessionError> {
    let page_size = bounded_page_size(page_size)?;
    let header = store::fetch(pool, evaluation)
        .await?
        .ok_or(SessionError::NotFound)?;
    let after = match cursor {
        None => None,
        Some(value) => Some(decode_cursor(value, evaluation)?),
    };
    if header.account_key != actor.account_key {
        return Err(SessionError::NotFound);
    }
    read_ready_page(pool, actor, &header, page_size, after, now_ms).await
}

async fn read_ready_page(
    pool: &sqlx::PgPool,
    actor: &Actor,
    header: &EvaluationHeader,
    page_size: u32,
    after: Option<i32>,
    now_ms: i64,
) -> Result<EvaluationPage, SessionError> {
    if header.account_key != actor.account_key {
        return Err(SessionError::NotFound);
    }
    if header.expires_at_ms <= now_ms {
        return Err(SessionError::Expired);
    }
    if let Some(reason) = header.invalidated_reason.as_deref() {
        return Err(invalidation_error(reason));
    }
    if header.state == "failed" {
        return Err(SessionError::Failed);
    }
    if header.state == "building" {
        return Err(SessionError::Building);
    }
    match &header.source {
        EvaluationSource::Saved {
            playlist_id,
            revision,
        } => {
            let Some(summary) = playlists_store::fetch_definition_by_key(
                pool,
                actor.account.as_uuid(),
                *playlist_id,
            )
            .await?
            else {
                return Err(SessionError::NotFound);
            };
            let access = super::authorization::access_for(actor, &summary);
            if access == DefinitionAccess::None {
                return Err(SessionError::NotFound);
            }
            if !summary.is_active {
                return Err(SessionError::Inactive);
            }
            if summary.revision != *revision {
                return Err(SessionError::DefinitionChanged);
            }
            if summary.result_policy.is_none() {
                return Err(SessionError::PolicyRequired);
            }
        }
        EvaluationSource::Draft { scope, .. } => {
            let scope = ManagementScope::parse(scope).unwrap_or(ManagementScope::Personal);
            if scope == ManagementScope::Catalog
                && !(actor.admin_catalog && actor.scope_allows("catalog.admin.read"))
            {
                return Err(SessionError::Forbidden);
            }
        }
    }
    if let Some(captured) = header.privacy_epoch {
        let current = crate::store::community_sharing::privacy_epoch(pool).await?;
        if current != captured {
            return Err(SessionError::PrivacyChanged);
        }
    }
    let after_ordinal = after.unwrap_or(0);
    let (items, has_more) = store::page(pool, header.id, after_ordinal, page_size).await?;
    let next_cursor = if has_more {
        items
            .last()
            .map(|item| encode_cursor(header.public_id, item.ordinal))
    } else {
        None
    };
    Ok(EvaluationPage {
        header: header.clone(),
        items,
        next_cursor,
    })
}

fn invalidation_error(reason: &str) -> SessionError {
    match reason {
        "evaluation_privacy_changed" => SessionError::PrivacyChanged,
        "evaluation_catalog_changed" => SessionError::CatalogChanged,
        "playlist_inactive" => SessionError::Inactive,
        _ => SessionError::DefinitionChanged,
    }
}

/// Export the complete ordered snapshot of a caller-owned session.
///
/// # Errors
/// Returns invalidation, expiry, authority or persistence failures.
pub async fn snapshot(
    pool: &sqlx::PgPool,
    actor: &Actor,
    now_ms: i64,
    evaluation: PublicId<kind::PlaylistEvaluation>,
) -> Result<EvaluationSnapshot, SessionError> {
    let header = store::fetch(pool, evaluation)
        .await?
        .ok_or(SessionError::NotFound)?;
    // Revalidate source state before reading any items.
    let validated = read_ready_page(pool, actor, &header, 1, Some(i32::MAX), now_ms).await;
    match validated {
        Ok(_) | Err(SessionError::InvalidCursor) => {}
        Err(error) => return Err(error),
    }
    if header.account_key != actor.account_key {
        return Err(SessionError::NotFound);
    }
    if header.expires_at_ms <= now_ms {
        return Err(SessionError::Expired);
    }
    if let Some(reason) = header.invalidated_reason.as_deref() {
        return Err(invalidation_error(reason));
    }
    if header.state != "ready" {
        return Err(if header.state == "building" {
            SessionError::Building
        } else {
            SessionError::Failed
        });
    }
    let items = store::all_items(pool, header.id).await?;
    Ok(EvaluationSnapshot { header, items })
}

/// Cancel a caller-owned transient session.
///
/// # Errors
/// Returns persistence failure only; another account's session is reported as
/// not found without disclosing it.
pub async fn cancel(
    pool: &sqlx::PgPool,
    actor: &Actor,
    evaluation: PublicId<kind::PlaylistEvaluation>,
) -> Result<(), SessionError> {
    let header = store::fetch(pool, evaluation).await?;
    let Some(header) = header else {
        return Ok(());
    };
    if header.account_key != actor.account_key {
        return Err(SessionError::NotFound);
    }
    store::cancel(pool, actor.account_key, evaluation).await?;
    Ok(())
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct CursorV1 {
    version: u8,
    evaluation_id: String,
    after_ordinal: u32,
}

fn encode_cursor(evaluation: PublicId<kind::PlaylistEvaluation>, after_ordinal: i32) -> String {
    let payload = CursorV1 {
        version: 1,
        evaluation_id: evaluation.to_hyphenated(),
        after_ordinal: u32::try_from(after_ordinal).unwrap_or(0),
    };
    let bytes = serde_json::to_vec(&payload).expect("cursor serializes");
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn decode_cursor(
    value: &str,
    evaluation: PublicId<kind::PlaylistEvaluation>,
) -> Result<i32, SessionError> {
    if value.is_empty() || value.len() > 512 {
        return Err(SessionError::InvalidCursor);
    }
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(value)
        .map_err(|_| SessionError::InvalidCursor)?;
    let payload: CursorV1 =
        serde_json::from_slice(&bytes).map_err(|_| SessionError::InvalidCursor)?;
    if payload.version != 1 || payload.evaluation_id != evaluation.to_hyphenated() {
        return Err(SessionError::InvalidCursor);
    }
    if payload.after_ordinal == 0 || payload.after_ordinal > 1_000_000 {
        return Err(SessionError::InvalidCursor);
    }
    i32::try_from(payload.after_ordinal).map_err(|_| SessionError::InvalidCursor)
}

impl core::fmt::Display for SessionError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(error_code(self))
    }
}

/// Stable error code for transport mapping.
#[must_use]
pub fn error_code(error: &SessionError) -> &'static str {
    match error {
        SessionError::NotFound => "not_found",
        SessionError::Forbidden => "forbidden",
        SessionError::Inactive => "playlist_inactive",
        SessionError::PolicyRequired => "result_policy_required",
        SessionError::RevisionConflict => "revision_conflict",
        SessionError::Building => "evaluation_building",
        SessionError::Failed => "evaluation_failed",
        SessionError::Expired => "evaluation_expired",
        SessionError::DefinitionChanged => "evaluation_definition_changed",
        SessionError::PrivacyChanged => "evaluation_privacy_changed",
        SessionError::CatalogChanged => "evaluation_catalog_changed",
        SessionError::Quota => "evaluation_limit",
        SessionError::StorageBusy => "evaluation_storage_busy",
        SessionError::IdempotencyConflict => "idempotency_conflict",
        SessionError::AutoplayDisabled => "autoplay_disabled",
        SessionError::InvalidCursor => "invalid_cursor",
        SessionError::Timeout => "evaluation_timeout",
        SessionError::Invalid(code, _) => code,
        SessionError::Mql(_) => "invalid_mql",
        SessionError::Store(store) => store.reason_code(),
    }
}

/// A compatibility-facing frozen membership.
#[derive(Debug, Clone)]
pub struct CompatEvaluation {
    /// Definition summary.
    pub summary: crate::store::playlists::PlaylistSummary,
    /// Frozen header.
    pub header: EvaluationHeader,
    /// Every ordered occurrence.
    pub items: Vec<EvaluationItem>,
}

/// Begin or reuse the account/source/mode compatibility evaluation for a
/// policy-backed dynamic definition.
///
/// Returns `Ok(None)` for static/concert definitions, which keep their stored
/// entry path.
///
/// # Errors
/// Returns authority, policy, state, quota or persistence failures. A building
/// binding is [`SessionError::Building`] so the adapter can return a retryable
/// response rather than start a second shuffled sequence.
pub async fn compat_saved(
    pool: &sqlx::PgPool,
    actor: &Actor,
    now_ms: i64,
    playlist: PublicId<kind::Playlist>,
    selection_mode: &str,
    allow_restart: bool,
) -> Result<Option<CompatEvaluation>, SessionError> {
    let summary = playlists_store::fetch_definition(pool, actor.account.as_uuid(), playlist)
        .await?
        .ok_or(SessionError::NotFound)?;
    if summary.kind != crate::store::playlists::PlaylistKind::Dynamic {
        return Ok(None);
    }
    let access = super::authorization::access_for(actor, &summary);
    if access == DefinitionAccess::None {
        return Err(SessionError::NotFound);
    }
    if !summary.is_active {
        return Err(SessionError::Inactive);
    }
    if summary.result_policy.is_none() {
        return Err(SessionError::PolicyRequired);
    }
    let internal = playlists_store::internal_id(pool, playlist)
        .await?
        .ok_or(SessionError::NotFound)?;
    let existing_binding =
        store::binding(pool, actor.account_key, internal, selection_mode).await?;
    if existing_binding.is_none() && !allow_restart {
        return Err(SessionError::Expired);
    }
    if let Some(existing) = existing_binding
        && let Some(header) = store::fetch_by_id(pool, existing).await?
    {
        let revision_matches = matches!(
            &header.source,
            EvaluationSource::Saved { revision, .. } if *revision == summary.revision
        );
        let privacy_matches = match header.privacy_epoch {
            Some(captured) => {
                crate::store::community_sharing::privacy_epoch(pool).await? == captured
            }
            None => true,
        };
        if header.invalidated_reason.is_none()
            && header.state != "failed"
            && revision_matches
            && privacy_matches
            && header.expires_at_ms > now_ms
        {
            if header.state == "building" {
                return Err(SessionError::Building);
            }
            let items = store::all_items(pool, header.id).await?;
            return Ok(Some(CompatEvaluation {
                summary,
                header,
                items,
            }));
        }
        if !allow_restart {
            return Err(if header.expires_at_ms <= now_ms {
                SessionError::Expired
            } else if !privacy_matches {
                SessionError::PrivacyChanged
            } else if header.state == "failed" {
                SessionError::Failed
            } else {
                SessionError::DefinitionChanged
            });
        }
    }
    let opened = begin_saved(
        pool,
        actor,
        now_ms,
        playlist,
        summary.revision,
        Some(selection_mode),
        Some(MAX_PAGE_SIZE),
        None,
    )
    .await?;
    store::set_binding(
        pool,
        actor.account_key,
        internal,
        selection_mode,
        opened.header.id,
    )
    .await?;
    let items = store::all_items(pool, opened.header.id).await?;
    Ok(Some(CompatEvaluation {
        summary,
        header: opened.header,
        items,
    }))
}

/// One bounded list-summary row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DefinitionSummary {
    /// Capped selected count.
    pub result_count: i64,
    /// Whether at least one eligible match lies beyond the capped selection.
    pub has_more_matches: bool,
    /// Sum of known selected duration milliseconds.
    pub known_duration_ms: i64,
}

/// Compute capped count/duration summaries for several policy-backed dynamic
/// definitions in one parameterized UNION ALL statement. List projections never
/// allocate evaluation sessions or issue one request per definition.
///
/// # Errors
/// Returns validation, policy or persistence failures.
#[allow(clippy::too_many_lines)]
pub async fn bounded_summaries(
    pool: &sqlx::PgPool,
    actor: &Actor,
    targets: &[(PublicId<kind::Playlist>, Program, ResultPolicy)],
) -> Result<std::collections::HashMap<PublicId<kind::Playlist>, DefinitionSummary>, SessionError> {
    use std::collections::{BTreeMap, HashMap};
    use std::fmt::Write as _;
    if targets.is_empty() {
        return Ok(HashMap::new());
    }
    // ADR-0038: one bounded summary evaluation per distinct normalized signature
    // within this request. Identical definitions share count and duration; there
    // is no cross-request or cross-account cache.
    let mut grouped: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (index, (_, program, policy)) in targets.iter().enumerate() {
        let signature_sql = mql::plan_bounded(program, policy, Some("signature"), false).sql;
        let signature = format!(
            "{}|{}|{}",
            policy.order.as_str(),
            policy.max_tracks,
            signature_sql
        );
        grouped.entry(signature).or_default().push(index);
    }
    let groups: Vec<Vec<usize>> = grouped.into_values().collect();
    let mut union = String::new();
    let mut params: Vec<mql::BindValue> = Vec::new();
    for (branch, members) in groups.iter().enumerate() {
        let (_, program, policy) = &targets[members[0]];
        let seed = seed();
        let compiled = mql::plan_bounded_with_ordinal(program, policy, Some(&seed), false);
        let base = params.len();
        let mut branch_sql = String::with_capacity(compiled.sql.len());
        let mut rest = compiled.sql.as_str();
        while let Some(at) = rest.find('$') {
            branch_sql.push_str(&rest[..at]);
            let tail = &rest[at + 1..];
            let digits: String = tail.chars().take_while(char::is_ascii_digit).collect();
            if digits.is_empty() {
                branch_sql.push('$');
                rest = tail;
                continue;
            }
            let number: usize = digits.parse().unwrap_or(0);
            if number > 2 {
                let _ = write!(branch_sql, "${}", 2 + base + (number - 2));
            } else {
                let _ = write!(branch_sql, "${number}");
            }
            rest = &tail[digits.len()..];
        }
        branch_sql.push_str(rest);
        params.extend(compiled.params);
        if branch > 0 {
            union.push_str(" UNION ALL ");
        }
        let _ = write!(
            union,
            "(SELECT {branch} AS branch, {}::bigint AS max_tracks, b.duration_ms, b.ordinal \
              FROM ({branch_sql}) b)",
            policy.max_tracks
        );
    }
    let sql = format!(
        "SELECT branch, LEAST(count(*), max_tracks)::bigint AS result_count, \
                count(*) > max_tracks AS has_more_matches, \
                COALESCE(sum(duration_ms) FILTER (WHERE ordinal <= max_tracks), 0)::bigint \
                    AS known_duration_ms \
         FROM ({union}) summary GROUP BY branch, max_tracks"
    );
    let mut tx = pool.begin().await?;
    // ADR-0038-C04: the complete summary SQL is bounded; timeout is explicit.
    sqlx::query("SET LOCAL statement_timeout = '3000ms'")
        .execute(&mut *tx)
        .await?;
    let mut query = sqlx::query_as::<_, (i32, i64, bool, i64)>(sqlx::AssertSqlSafe(sql));
    query = query
        .bind(actor.account_key)
        .bind(actor.account.as_uuid().to_string());
    for value in params {
        query = match value {
            mql::BindValue::Int(number) => query.bind(number),
            mql::BindValue::Text(text) => query.bind(text),
            mql::BindValue::Bool(flag) => query.bind(flag),
            mql::BindValue::TextList(list) => query.bind(list),
            mql::BindValue::IntList(list) => query.bind(list),
            mql::BindValue::BoolList(list) => query.bind(list),
        };
    }
    let rows = query.fetch_all(&mut *tx).await.map_err(|error| {
        if is_statement_timeout(&error) {
            SessionError::Timeout
        } else {
            SessionError::Store(StoreError::Database(error))
        }
    })?;
    tx.commit().await?;
    let mut result = HashMap::new();
    for (branch, result_count, has_more_matches, known_duration_ms) in rows {
        let Some(members) = groups.get(usize::try_from(branch).unwrap_or(usize::MAX)) else {
            continue;
        };
        for member in members {
            if let Some((playlist, _, _)) = targets.get(*member) {
                result.insert(
                    *playlist,
                    DefinitionSummary {
                        result_count,
                        has_more_matches,
                        known_duration_ms,
                    },
                );
            }
        }
    }
    Ok(result)
}
