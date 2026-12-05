//! Strict definition interchange: native schema, legacy C# adoption and
//! normalized import plans.
//!
//! Only the three documented SQL token sequences and three draft aliases are
//! recognized. Arbitrary SQL is never executed or sent to PostgreSQL, and a
//! foreign account id is never interpreted as the caller's identity.

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use serde::Deserialize;
use serde_json::Value;
use sqlx::types::Uuid;

use super::authorization::Actor;
use super::definition::DefinitionInput;
use crate::store::StoreError;
use crate::store::playlist_imports::{self as store, ImportApplyError, ImportPlan, NewImportPlan};
use crate::store::playlists::{ManagementScope, ResultOrder, ResultPolicy, Visibility};

/// Interchange failure.
#[derive(Debug)]
pub enum ImportError {
    /// Structured invalid document.
    Invalid {
        /// Stable code.
        code: &'static str,
        /// Bounded message.
        message: String,
    },
    /// Native MQL validation errors.
    Mql(Vec<crate::mql::MqlError>),
    /// Not discoverable.
    NotFound,
    /// Requires catalog authority.
    Forbidden,
    /// Expired plan or session.
    Expired,
    /// Required acknowledgement missing.
    AcknowledgementRequired,
    /// Source mapping conflict.
    SourceConflict,
    /// Revision conflict.
    RevisionConflict,
    /// Storage saturated.
    StorageBusy,
    /// Persistence failure.
    Store(StoreError),
}

impl From<sqlx::Error> for ImportError {
    fn from(error: sqlx::Error) -> Self {
        Self::Store(StoreError::Database(error))
    }
}

impl From<StoreError> for ImportError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<ImportApplyError> for ImportError {
    fn from(error: ImportApplyError) -> Self {
        match error {
            ImportApplyError::Database(error) => Self::Store(StoreError::Database(error)),
            ImportApplyError::NotFound => Self::NotFound,
            ImportApplyError::Expired => Self::Expired,
            ImportApplyError::RevisionConflict => Self::RevisionConflict,
            ImportApplyError::Conflict("import_storage_busy") => Self::StorageBusy,
            ImportApplyError::Conflict("import_acknowledgement_required") => {
                Self::AcknowledgementRequired
            }
            ImportApplyError::Conflict(_) => Self::SourceConflict,
        }
    }
}

fn invalid(code: &'static str, message: impl Into<String>) -> ImportError {
    ImportError::Invalid {
        code,
        message: message.into(),
    }
}

/// Explicit legacy source identity supplied by the operator.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SourceOverride {
    /// Source namespace.
    pub namespace: String,
    /// Source installation instance.
    pub instance: String,
}

/// Submission body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImportSubmission {
    /// The JSON object to review.
    pub document: Value,
    /// `create` (default), `replace` or `copy`.
    pub mode: Option<String>,
    /// Existing target for replace.
    pub target_playlist_id: Option<String>,
    /// Expected target revision for replace.
    pub revision: Option<i64>,
    /// Explicit source identity for a legacy file.
    pub source_override: Option<SourceOverride>,
}

/// Parsed source identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportSource {
    /// Namespace.
    pub namespace: String,
    /// Instance.
    pub instance: String,
    /// Reference.
    pub reference: String,
}

/// One normalized import candidate.
#[derive(Debug, Clone)]
pub struct ParsedImport {
    /// Source identity.
    pub source: ImportSource,
    /// Normalized editable definition.
    pub definition: DefinitionInput,
    /// Desired lifecycle state from the source document.
    pub is_active: bool,
    /// Warning codes.
    pub warnings: Vec<&'static str>,
    /// Required acknowledgement codes.
    pub acknowledgements: Vec<&'static str>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NativeSource {
    namespace: String,
    instance: String,
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NativePolicy {
    order: String,
    max_tracks: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[allow(dead_code)]
struct NativeDoc {
    schema: String,
    source: NativeSource,
    title: String,
    #[serde(default)]
    description: Option<String>,
    kind: String,
    visibility: String,
    is_active: bool,
    mql_version: String,
    mql_query: String,
    result_policy: NativePolicy,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[allow(dead_code)]
struct LegacyDoc {
    id: String,
    is_enabled: Option<bool>,
    name: String,
    comment: Option<String>,
    is_public: Option<bool>,
    for_user_id: Option<String>,
    song_selection_where: Option<String>,
    song_selection_order: Option<String>,
    song_limit: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[allow(dead_code)]
struct DraftDoc {
    schema_version: i64,
    id: String,
    is_enabled: Option<bool>,
    name: String,
    comment: Option<String>,
    is_public: Option<bool>,
    for_user_id: Option<String>,
    entity_type: Option<String>,
    mql_query: Option<String>,
    order_by: Option<String>,
    song_limit: Option<i64>,
}

fn check_size(document: &Value) -> Result<(), ImportError> {
    fn depth(value: &Value) -> usize {
        match value {
            Value::Array(items) => 1 + items.iter().map(depth).max().unwrap_or(0),
            Value::Object(map) => 1 + map.values().map(depth).max().unwrap_or(0),
            _ => 1,
        }
    }
    let bytes = serde_json::to_vec(document)
        .map_err(|_| invalid("invalid_json", "document is not valid JSON"))?;
    if bytes.len() > 256 * 1024 {
        return Err(invalid(
            "document_too_large",
            "document must be at most 256 KiB",
        ));
    }
    if depth(document) > 16 {
        return Err(invalid(
            "document_too_deep",
            "document nesting must be at most 16",
        ));
    }
    Ok(())
}

fn normalize_ws(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn legacy_predicate(value: &str) -> Result<(&'static str, Option<&'static str>), ImportError> {
    let normalized = normalize_ws(value);
    let draft = value.trim().to_lowercase();
    match draft.as_str() {
        "starred:true" => return Ok(("preference.favorite = true", None)),
        "rating:>0" => return Ok(("preference.rating > 0", None)),
        "anyrating:>0" => {
            return Ok((
                "community.has_rating = true",
                Some("community_ratings_opt_in_only"),
            ));
        }
        _ => {}
    }
    match normalized.as_str() {
        "us.\"userid\" = %userid% and us.\"isstarred\"" => Ok(("preference.favorite = true", None)),
        "us.\"userid\" = %userid% and us.\"rating\" > 0" => Ok(("preference.rating > 0", None)),
        "us.\"rating\" > 0" => Ok((
            "community.has_rating = true",
            Some("community_ratings_opt_in_only"),
        )),
        _ => Err(invalid(
            "unsupported_legacy_predicate",
            "author the equivalent mql/1 predicate manually; this SQL form is not accepted",
        )),
    }
}

fn legacy_order(value: Option<&str>) -> &'static str {
    match value.map(str::trim) {
        Some(value)
            if value.eq_ignore_ascii_case("random()") || value.eq_ignore_ascii_case("random") =>
        {
            "random"
        }
        _ => "random",
    }
}

fn legacy_limit(value: Option<i64>, acknowledgements: &mut Vec<&'static str>) -> i64 {
    match value {
        Some(limit) if (1..=1_000).contains(&limit) => limit,
        Some(_) => 0,
        None => {
            acknowledgements.push("default_result_policy");
            100
        }
    }
}

fn native_definition(
    title: String,
    description: Option<String>,
    visibility: &str,
    mql_query: &str,
    order: &str,
    max_tracks: i64,
) -> Result<DefinitionInput, ImportError> {
    let visibility = match visibility {
        "private" => Visibility::Private,
        "public" => Visibility::Public,
        _ => {
            return Err(invalid(
                "invalid_visibility",
                "visibility must be private or public",
            ));
        }
    };
    let policy = ResultPolicy::parse(order, max_tracks).map_err(|_| {
        invalid(
            "invalid_result_policy",
            "result policy requires a known order and maxTracks 1-1000",
        )
    })?;
    Ok(DefinitionInput {
        title,
        description,
        visibility,
        mql_version: "mql/1".to_owned(),
        mql_query: mql_query.to_owned(),
        result_policy: policy,
    })
}

/// Parse and normalize one import document.
///
/// # Errors
/// Returns structured invalid-input, unsupported legacy or MQL failures.
pub fn parse_document(
    document: &Value,
    source_override: Option<&SourceOverride>,
) -> Result<ParsedImport, ImportError> {
    check_size(document)?;
    if document.get("schema").and_then(Value::as_str) == Some("melodee-dynamic-playlist/1") {
        let doc: NativeDoc = serde_json::from_value(document.clone()).map_err(|_| {
            invalid(
                "invalid_document",
                "the native definition document has unknown, missing or mistyped fields",
            )
        })?;
        if doc.kind != "dynamic" {
            return Err(invalid(
                "invalid_kind",
                "only a dynamic definition is portable",
            ));
        }
        if doc.mql_version != "mql/1" {
            return Err(invalid(
                "unsupported_mql_version",
                "mqlVersion must be mql/1",
            ));
        }
        for value in [&doc.source.namespace, &doc.source.instance, &doc.source.id] {
            if value.trim().is_empty() || value.chars().count() > 200 {
                return Err(invalid(
                    "invalid_source",
                    "source namespace, instance and id must be 1-200 characters",
                ));
            }
        }
        let definition = native_definition(
            doc.title,
            doc.description,
            &doc.visibility,
            &doc.mql_query,
            &doc.result_policy.order,
            doc.result_policy.max_tracks,
        )?;
        crate::mql::parse(&definition.mql_query).map_err(ImportError::Mql)?;
        let mut acknowledgements = Vec::new();
        if definition.mql_query.contains("community.has_rating") {
            acknowledgements.push("community_population_explained");
        }
        return Ok(ParsedImport {
            source: ImportSource {
                namespace: doc.source.namespace,
                instance: doc.source.instance,
                reference: doc.source.id,
            },
            definition,
            is_active: doc.is_active,
            warnings: Vec::new(),
            acknowledgements,
        });
    }
    if document.get("schemaVersion").and_then(Value::as_i64) == Some(2) {
        let doc: DraftDoc = serde_json::from_value(document.clone()).map_err(|_| {
            invalid(
                "invalid_document",
                "the draft wrapper has unknown or missing fields",
            )
        })?;
        return parse_legacy(
            doc.id,
            doc.is_enabled,
            doc.name,
            doc.comment,
            doc.is_public,
            doc.for_user_id,
            doc.entity_type.as_deref(),
            doc.mql_query.as_deref(),
            None,
            doc.order_by.as_deref(),
            doc.song_limit,
            source_override,
        );
    }
    let doc: LegacyDoc = serde_json::from_value(document.clone()).map_err(|_| {
        invalid(
            "invalid_document",
            "the legacy document has unknown or missing fields",
        )
    })?;
    parse_legacy(
        doc.id,
        doc.is_enabled,
        doc.name,
        doc.comment,
        doc.is_public,
        doc.for_user_id,
        None,
        None,
        doc.song_selection_where.as_deref(),
        doc.song_selection_order.as_deref(),
        doc.song_limit,
        source_override,
    )
}

#[allow(clippy::too_many_arguments, clippy::needless_pass_by_value)] // explicit legacy vocabulary
fn parse_legacy(
    id: String,
    is_enabled: Option<bool>,
    name: String,
    comment: Option<String>,
    is_public: Option<bool>,
    for_user_id: Option<String>,
    entity_type: Option<&str>,
    draft_query: Option<&str>,
    sql_query: Option<&str>,
    order: Option<&str>,
    song_limit: Option<i64>,
    source_override: Option<&SourceOverride>,
) -> Result<ParsedImport, ImportError> {
    if for_user_id.is_some_and(|value| !value.trim().is_empty()) {
        return Err(invalid(
            "unsupported_user_scope",
            "a legacy account-targeted definition cannot be imported; remove forUserId and author mql/1",
        ));
    }
    if draft_query.is_some() && sql_query.is_some() {
        return Err(invalid(
            "invalid_document",
            "mixed SQL and draft-query sources are not accepted",
        ));
    }
    if let Some(entity) = entity_type
        && !matches!(entity, "songs" | "tracks")
    {
        return Err(invalid(
            "unsupported_entity",
            "only songs/tracks draft entities are convertible",
        ));
    }
    let Some(is_enabled) = is_enabled else {
        return Err(invalid(
            "invalid_document",
            "the legacy isEnabled field is required",
        ));
    };
    let Some(is_public) = is_public else {
        return Err(invalid(
            "invalid_document",
            "the legacy isPublic field is required",
        ));
    };
    let Some(source_override) = source_override else {
        return Err(invalid(
            "unsupported_legacy_predicate",
            "an explicit source namespace and instance are required for a legacy file",
        ));
    };
    let reference = Uuid::parse_str(id.trim())
        .map_err(|_| invalid("invalid_source", "the legacy id is not a UUID"))?
        .to_string();
    let mut warnings = Vec::new();
    let mut acknowledgements = Vec::new();
    let (query, ack) = if let Some(query) = draft_query {
        legacy_predicate(query)?
    } else if let Some(query) = sql_query {
        legacy_predicate(query)?
    } else {
        return Err(invalid(
            "invalid_document",
            "the legacy document has no predicate",
        ));
    };
    if let Some(ack) = ack {
        acknowledgements.push(ack);
    }
    let order = legacy_order(order);
    if order == "random" {
        warnings.push("legacy_order_defaulted");
    }
    let limit = if song_limit.is_some_and(|limit| !(1..=1_000).contains(&limit)) {
        return Err(invalid(
            "invalid_result_policy",
            "songLimit must be an integer from 1 to 1000",
        ));
    } else {
        legacy_limit(song_limit, &mut acknowledgements)
    };
    let definition = native_definition(
        name,
        comment,
        if is_public { "public" } else { "private" },
        query,
        order,
        limit,
    )?;
    if definition.mql_query.contains("community.has_rating") {
        acknowledgements.push("community_population_explained");
    }
    Ok(ParsedImport {
        source: ImportSource {
            namespace: source_override.namespace.clone(),
            instance: source_override.instance.clone(),
            reference,
        },
        definition,
        is_active: is_enabled,
        warnings,
        acknowledgements,
    })
}

/// Preview result returned to a client.
#[derive(Debug, Clone)]
pub struct PreviewResult {
    /// Durable plan id when the review produced an applicable plan.
    pub plan_id: Option<Uuid>,
    /// Plan expiry epoch milliseconds.
    pub expires_at_ms: Option<i64>,
    /// Normalized definition fields.
    pub normalized: Option<DefinitionInput>,
    /// Source identity.
    pub source: Option<ImportSource>,
    /// `create`, `noop`, `conflict`, `replace` or `copy`.
    pub decision: &'static str,
    /// Changed-field codes.
    pub differences: Vec<&'static str>,
    /// Warning codes.
    pub warnings: Vec<&'static str>,
    /// Required acknowledgement codes.
    pub acknowledgements: Vec<&'static str>,
    /// Structured errors.
    pub errors: Vec<(&'static str, String)>,
    /// Whether apply is permitted.
    pub can_apply: bool,
    /// Target playlist public id.
    pub target_playlist_id: Option<String>,
    /// Target revision.
    pub target_revision: Option<i64>,
}

fn mode_name(mode: Option<&str>) -> Result<&'static str, ImportError> {
    match mode.unwrap_or("create") {
        "create" => Ok("create"),
        "replace" => Ok("replace"),
        "copy" => Ok("copy"),
        other => Err(invalid(
            "invalid_mode",
            format!("mode must be create, replace or copy, not {other:?}"),
        )),
    }
}

fn digest_of(
    definition: &DefinitionInput,
    source: &ImportSource,
    scope: &str,
    mode: &str,
) -> String {
    super::export::definition_digest_for_import(definition, source, scope, mode)
}

fn scope_key(actor: &Actor, scope: ManagementScope) -> String {
    match scope {
        ManagementScope::Catalog => "catalog".to_owned(),
        ManagementScope::Personal => actor.account_key.to_string(),
    }
}

/// Preview an import and persist a bounded plan when the review is applicable.
///
/// # Errors
/// Returns authority, storage or persistence failures. Semantic document errors
/// are returned as a structured `PreviewResult` with `can_apply=false`.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_lines)]
pub async fn preview(
    pool: &sqlx::PgPool,
    actor: &Actor,
    scope: ManagementScope,
    submission: &ImportSubmission,
    now: Timestamp,
) -> Result<PreviewResult, ImportError> {
    if scope == ManagementScope::Catalog
        && !(actor.admin_catalog && actor.scope_allows("catalog.admin.write"))
    {
        return Err(ImportError::Forbidden);
    }
    let mode = mode_name(submission.mode.as_deref())?;
    let parsed = match parse_document(&submission.document, submission.source_override.as_ref()) {
        Ok(parsed) => parsed,
        Err(ImportError::Invalid { code, message }) => {
            return Ok(PreviewResult {
                plan_id: None,
                expires_at_ms: None,
                normalized: None,
                source: None,
                decision: "create",
                differences: Vec::new(),
                warnings: Vec::new(),
                acknowledgements: Vec::new(),
                errors: vec![(code, message)],
                can_apply: false,
                target_playlist_id: None,
                target_revision: None,
            });
        }
        Err(ImportError::Mql(errors)) => {
            return Ok(PreviewResult {
                plan_id: None,
                expires_at_ms: None,
                normalized: None,
                source: None,
                decision: "create",
                differences: Vec::new(),
                warnings: Vec::new(),
                acknowledgements: Vec::new(),
                errors: errors
                    .into_iter()
                    .map(|error| (error.code, error.message))
                    .collect(),
                can_apply: false,
                target_playlist_id: None,
                target_revision: None,
            });
        }
        Err(error) => return Err(error),
    };
    let scope_key = scope_key(actor, scope);
    let existing = store::find_source(
        pool,
        &scope_key,
        &parsed.source.namespace,
        &parsed.source.instance,
        &parsed.source.reference,
    )
    .await?;
    let semantic = digest_of(&parsed.definition, &parsed.source, scope.as_str(), mode);
    let target_id = submission
        .target_playlist_id
        .as_deref()
        .map(|value| {
            PublicId::<kind::Playlist>::parse(value)
                .map(PublicId::as_uuid)
                .map_err(|_| invalid("invalid_target", "targetPlaylistId is not a playlist UUID"))
        })
        .transpose()?;
    let mut decision = "create";
    let mut can_apply = true;
    let mut differences = Vec::new();
    let mut target_revision = submission.revision;
    match mode {
        "create" => {
            if let Some(mapping) = &existing {
                let target = PublicId::<kind::Playlist>::from_uuid(mapping.target_public_id);
                let summary = crate::store::playlists::fetch_definition(
                    pool,
                    actor.account.as_uuid(),
                    target,
                )
                .await?
                .ok_or(ImportError::SourceConflict)?;
                if mapping.retired_tombstone || summary.revision == 0 {
                    decision = "conflict";
                    can_apply = false;
                } else if mapping.applied_definition_digest == semantic {
                    decision = "noop";
                    can_apply = false;
                    target_revision = Some(summary.revision);
                } else {
                    decision = "conflict";
                    can_apply = false;
                }
            }
        }
        "replace" => {
            let target = target_id.ok_or_else(|| {
                invalid(
                    "invalid_target",
                    "replace requires targetPlaylistId and revision",
                )
            })?;
            if submission.revision.is_none() {
                return Err(invalid(
                    "invalid_target",
                    "replace requires the reviewed target revision",
                ));
            }
            decision = "replace";
            differences.push("content");
            let _ = target;
        }
        "copy" => {
            decision = "copy";
        }
        _ => {}
    }
    if let Some(mapping) = &existing
        && mode == "create"
        && mapping.applied_definition_digest != semantic
    {
        differences.push("content");
    }
    let plan = store::create_plan(
        pool,
        &NewImportPlan {
            account_key: actor.account_key,
            destination_scope: scope.as_str(),
            mode,
            source_namespace: &parsed.source.namespace,
            source_instance: &parsed.source.instance,
            source_reference: Some(&parsed.source.reference),
            target_public_id: target_id,
            expected_revision: submission.revision,
            title: &parsed.definition.title,
            description: parsed.definition.description.as_deref(),
            visibility: parsed.definition.visibility.as_str(),
            is_active: parsed.is_active,
            mql_version: &parsed.definition.mql_version,
            mql_query: &parsed.definition.mql_query,
            result_order: parsed.definition.result_policy.order.as_str(),
            result_max_tracks: parsed.definition.result_policy.max_tracks,
            semantic_digest: &semantic,
            warnings: &parsed.warnings,
            acknowledgements: &parsed.acknowledgements,
            decision,
            can_apply,
        },
        i64::try_from(now.as_millis()).unwrap_or(i64::MAX),
    )
    .await?;
    Ok(PreviewResult {
        plan_id: Some(plan.public_id),
        expires_at_ms: Some(plan.expires_at_ms),
        normalized: Some(parsed.definition),
        source: Some(parsed.source),
        decision,
        differences,
        warnings: parsed.warnings,
        acknowledgements: parsed.acknowledgements,
        errors: Vec::new(),
        can_apply,
        target_playlist_id: plan.target_public_id.map(|id| id.to_string()),
        target_revision,
    })
}

/// Apply a previewed plan.
///
/// # Errors
/// Returns authority, expiry, acknowledgement, conflict or persistence failures.
pub async fn apply(
    pool: &sqlx::PgPool,
    actor: &Actor,
    scope: ManagementScope,
    plan_id: PublicId<kind::Operation>,
    acknowledgements: &[String],
    idempotency_key: &str,
    now: Timestamp,
) -> Result<(PublicId<kind::Playlist>, i64), ImportError> {
    if scope == ManagementScope::Catalog
        && !(actor.admin_catalog && actor.scope_allows("catalog.admin.write"))
    {
        return Err(ImportError::Forbidden);
    }
    let plan = store::find_plan(pool, actor.account_key, plan_id.as_uuid())
        .await
        .map_err(|error| ImportError::Store(StoreError::Database(error)))?
        .ok_or(ImportError::NotFound)?;
    if plan.destination_scope != scope.as_str() {
        return Err(ImportError::NotFound);
    }
    let applied = store::apply_plan(
        pool,
        actor.account_key,
        plan_id.as_uuid(),
        acknowledgements,
        idempotency_key,
        i64::try_from(now.as_millis()).unwrap_or(i64::MAX),
    )
    .await?;
    Ok((
        PublicId::<kind::Playlist>::from_uuid(applied.playlist_id),
        applied.revision,
    ))
}

/// Plan metadata for tests.
#[must_use]
pub fn plan_decision(plan: &ImportPlan) -> &str {
    &plan.decision
}

/// Validate that an order name is in the fixed allowlist.
#[must_use]
pub fn known_order(value: &str) -> bool {
    ResultOrder::parse(value).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Value {
        let text = match name {
            "users-starred-songs.json" => {
                include_str!("../../tests/fixtures/dynamic_playlists/users-starred-songs.json")
            }
            "users-rated-songs.json" => {
                include_str!("../../tests/fixtures/dynamic_playlists/users-rated-songs.json")
            }
            "rated-songs.json" => {
                include_str!("../../tests/fixtures/dynamic_playlists/rated-songs.json")
            }
            "users-starred-songs.draft.json" => include_str!(
                "../../tests/fixtures/dynamic_playlists/users-starred-songs.draft.json"
            ),
            "users-rated-songs.draft.json" => {
                include_str!("../../tests/fixtures/dynamic_playlists/users-rated-songs.draft.json")
            }
            "rated-songs.draft.json" => {
                include_str!("../../tests/fixtures/dynamic_playlists/rated-songs.draft.json")
            }
            "users-starred-songs.native.json" => include_str!(
                "../../tests/fixtures/dynamic_playlists/users-starred-songs.native.json"
            ),
            "users-rated-songs.native.json" => {
                include_str!("../../tests/fixtures/dynamic_playlists/users-rated-songs.native.json")
            }
            "rated-songs.native.json" => {
                include_str!("../../tests/fixtures/dynamic_playlists/rated-songs.native.json")
            }
            "top-played-synthetic.json" => {
                include_str!("../../tests/fixtures/dynamic_playlists/top-played-synthetic.json")
            }
            _ => panic!("unknown fixture {name}"),
        };
        serde_json::from_str(text).expect("fixture JSON")
    }

    fn override_source() -> SourceOverride {
        SourceOverride {
            namespace: "legacy-csharp".to_owned(),
            instance: "dynamic-playlist-example-fixture".to_owned(),
        }
    }

    #[test]
    fn converts_every_sql_and_draft_example_to_the_exact_native_definition() {
        let cases = [
            (
                "users-starred-songs.json",
                "preference.favorite = true",
                "Your Favorite Tracks",
                "Tracks you have favorited (starred).",
                false,
            ),
            (
                "users-rated-songs.json",
                "preference.rating > 0",
                "Your Rated Tracks",
                "Tracks you have rated.",
                false,
            ),
            (
                "rated-songs.json",
                "community.has_rating = true",
                "Rated Tracks",
                "Tracks participating listeners have rated.",
                true,
            ),
        ];
        for (name, query, title, description, community) in cases {
            let parsed = parse_document(&fixture(name), Some(&override_source())).expect(name);
            assert_eq!(parsed.definition.mql_query, query);
            assert_eq!(parsed.definition.title, title);
            assert_eq!(parsed.definition.description.as_deref(), Some(description));
            assert_eq!(parsed.definition.mql_version, "mql/1");
            assert_eq!(parsed.definition.result_policy.order, ResultOrder::Random);
            assert_eq!(parsed.definition.result_policy.max_tracks, 100);
            assert_eq!(parsed.definition.visibility, Visibility::Public);
            assert!(parsed.is_active);
            assert_eq!(parsed.source.namespace, "legacy-csharp");
            assert_eq!(parsed.source.instance, "dynamic-playlist-example-fixture");
            assert_eq!(
                parsed
                    .acknowledgements
                    .contains(&"community_ratings_opt_in_only"),
                community
            );
        }
    }

    #[test]
    fn draft_wrappers_and_sql_documents_agree_on_the_normalized_definition() {
        for (sql, draft) in [
            ("users-starred-songs.json", "users-starred-songs.draft.json"),
            ("users-rated-songs.json", "users-rated-songs.draft.json"),
            ("rated-songs.json", "rated-songs.draft.json"),
        ] {
            let left = parse_document(&fixture(sql), Some(&override_source())).expect(sql);
            let right = parse_document(&fixture(draft), Some(&override_source())).expect(draft);
            assert_eq!(left.definition.mql_query, right.definition.mql_query);
            assert_eq!(left.definition.title, right.definition.title);
            assert_eq!(left.source, right.source);
        }
    }

    #[test]
    fn native_examples_parse_and_do_not_acquire_consent() {
        let parsed = parse_document(
            &fixture("rated-songs.native.json"),
            Some(&override_source()),
        )
        .expect("native");
        assert_eq!(parsed.definition.mql_query, "community.has_rating = true");
        assert!(
            !parsed
                .acknowledgements
                .contains(&"community_ratings_opt_in_only")
        );
        let top = parse_document(&fixture("top-played-synthetic.json"), None).expect("top");
        assert_eq!(top.definition.mql_query, "history.play_count > 0");
        assert_eq!(
            top.definition.result_policy.order,
            ResultOrder::PlayCountDesc
        );
        assert_eq!(top.definition.visibility, Visibility::Private);
        assert!(!top.is_active);
    }

    #[test]
    fn arbitrary_sql_is_rejected_without_execution() {
        let mut document = fixture("rated-songs.json");
        document["songSelectionWhere"] =
            Value::String("us.\"Rating\" > 0; DROP TABLE track".into());
        let error = parse_document(&document, Some(&override_source())).expect_err("rejected");
        assert!(matches!(
            error,
            ImportError::Invalid {
                code: "unsupported_legacy_predicate",
                ..
            }
        ));
    }

    #[test]
    fn foreign_user_scope_and_mixed_sources_are_rejected() {
        let mut document = fixture("users-starred-songs.json");
        document["forUserId"] = Value::String("00000000-0000-4000-8000-000000000001".into());
        assert!(matches!(
            parse_document(&document, Some(&override_source())),
            Err(ImportError::Invalid {
                code: "unsupported_user_scope",
                ..
            })
        ));
        let mut mixed = fixture("rated-songs.draft.json");
        mixed["songSelectionWhere"] = Value::String("us.\"Rating\" > 0".into());
        assert!(matches!(
            parse_document(&mixed, Some(&override_source())),
            Err(ImportError::Invalid {
                code: "invalid_document",
                ..
            })
        ));
    }

    #[test]
    fn native_document_rejects_authority_and_consent_fields() {
        let mut document = fixture("users-starred-songs.native.json");
        document["managementScope"] = Value::String("catalog".into());
        assert!(matches!(
            parse_document(&document, None),
            Err(ImportError::Invalid {
                code: "invalid_document",
                ..
            })
        ));
        let mut consent = fixture("users-starred-songs.native.json");
        consent["shareRatingsWithCommunity"] = Value::Bool(true);
        assert!(matches!(
            parse_document(&consent, None),
            Err(ImportError::Invalid {
                code: "invalid_document",
                ..
            })
        ));
    }

    #[test]
    fn missing_legacy_limit_proposes_100_with_acknowledgement() {
        let mut document = fixture("users-starred-songs.json");
        document
            .as_object_mut()
            .expect("object")
            .remove("songLimit");
        let parsed = parse_document(&document, Some(&override_source())).expect("parsed");
        assert_eq!(parsed.definition.result_policy.max_tracks, 100);
        assert!(parsed.acknowledgements.contains(&"default_result_policy"));
    }

    #[test]
    fn legacy_document_without_explicit_source_is_rejected() {
        assert!(matches!(
            parse_document(&fixture("users-starred-songs.json"), None),
            Err(ImportError::Invalid {
                code: "unsupported_legacy_predicate",
                ..
            })
        ));
    }
}
