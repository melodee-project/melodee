//! MQL → parameterized PostgreSQL compiler and executor.
//!
//! The compiler never interpolates user text into SQL: every literal and the
//! account identity are bound parameters. The account (`$1`) and its public
//! identifier (`$2`) are injected by the server, so `preference.*` and
//! `history.*` predicates can only observe the caller's own state.
//!
//! Ordering is deterministic (`title_key`, `id`) and the cursor is an opaque
//! base64url encoding of that pair, so pages are stable across changes and no
//! internal identifier is exposed as a raw cursor.

use std::fmt::Write as _;

use base64::Engine;
use melodee_domain::public_id::PublicId;
use melodee_domain::public_id::kind;
use sqlx::PgPool;

use super::MAX_LIST;
use super::parser::{CompareOp, Expr, Field, Program, Value, ValueKind};
use crate::store::StoreError;

/// A bound parameter value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindValue {
    /// Integer.
    Int(i64),
    /// Text.
    Text(String),
    /// Boolean.
    Bool(bool),
    /// Text array (`in` / `not in`).
    TextList(Vec<String>),
    /// Integer array.
    IntList(Vec<i64>),
    /// Boolean array.
    BoolList(Vec<bool>),
}

/// A compiled query ready for execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledQuery {
    /// SQL text with numbered placeholders.
    pub sql: String,
    /// Bind values in placeholder order.
    pub params: Vec<BindValue>,
    /// Whether the base query matched at most one page.
    pub source_len: usize,
}

/// One keyset cursor position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cursor {
    /// `track.title_key`.
    pub title_key: String,
    /// Internal track key.
    pub id: i64,
}

/// Encode a keyset cursor.
#[must_use]
pub fn encode_cursor(title_key: &str, id: i64) -> String {
    let raw = format!("{title_key}\u{1f}{id}");
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw.as_bytes())
}

/// Decode a keyset cursor.
#[must_use]
pub fn decode_cursor(value: &str) -> Option<Cursor> {
    if value.is_empty() || value.len() > 512 {
        return None;
    }
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(value)
        .ok()?;
    let text = String::from_utf8(bytes).ok()?;
    let (title_key, id) = text.rsplit_once('\u{1f}')?;
    if title_key.chars().count() > 4_000 {
        return None;
    }
    Some(Cursor {
        title_key: title_key.to_owned(),
        id: id.parse().ok()?,
    })
}

fn escape_like(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\\' | '%' | '_' => {
                escaped.push('\\');
                escaped.push(character);
            }
            other => escaped.push(other),
        }
    }
    escaped
}

struct Builder {
    params: Vec<BindValue>,
}

impl Builder {
    fn placeholder(&mut self, value: BindValue) -> String {
        self.params.push(value);
        format!("${}", self.params.len() + 2)
    }

    fn scalar(field: Field) -> Option<String> {
        let sql = match field {
            Field::TrackTitle => "t.title",
            Field::TrackDurationMs => "pd.duration_ms",
            Field::QualityScore => {
                "(SELECT q.combined_score FROM quality_assessment q \
                  WHERE q.track_id = t.id AND q.retired_at IS NULL)"
            }
            Field::QualityEligible => {
                "(SELECT q.eligible FROM quality_assessment q \
                  WHERE q.track_id = t.id AND q.retired_at IS NULL)"
            }
            Field::AssetFormat => "pd.media_format",
            Field::AssetBitrate => "pd.bitrate_kbps",
            Field::Favorite => {
                "EXISTS (SELECT 1 FROM track_favorite tf \
                  WHERE tf.track_id = t.id AND tf.account_id = $1)"
            }
            Field::Rating => {
                "(SELECT tr.rating FROM track_rating tr \
                  WHERE tr.track_id = t.id AND tr.account_id = $1)"
            }
            Field::Disliked => {
                "EXISTS (SELECT 1 FROM track_dislike td \
                  WHERE td.track_id = t.id AND td.account_id = $1)"
            }
            Field::ArtistFavorite => {
                "(EXISTS (SELECT 1 FROM track_artist_credit tac \
                   JOIN artist_favorite af ON af.artist_id = tac.artist_id \
                     AND af.account_id = $1 \
                   WHERE tac.track_id = t.id AND tac.role = 'primary_artist') \
                  OR (NOT EXISTS (SELECT 1 FROM track_artist_credit tac \
                                  WHERE tac.track_id = t.id AND tac.role = 'primary_artist') \
                      AND EXISTS (SELECT 1 FROM release_membership rm \
                        JOIN release r ON r.id = rm.release_id \
                        JOIN artist_favorite af ON af.artist_id = r.main_artist_id \
                          AND af.account_id = $1 \
                        WHERE rm.track_id = t.id)))"
            }
            Field::ArtistRating => {
                "COALESCE((SELECT ar.rating FROM track_artist_credit tac \
                   JOIN artist_rating ar ON ar.artist_id = tac.artist_id \
                     AND ar.account_id = $1 \
                   WHERE tac.track_id = t.id AND tac.role = 'primary_artist' \
                   ORDER BY tac.position LIMIT 1), \
                  (SELECT ar.rating FROM release_membership rm \
                   JOIN release r ON r.id = rm.release_id \
                   JOIN artist_rating ar ON ar.artist_id = r.main_artist_id \
                     AND ar.account_id = $1 \
                   WHERE rm.track_id = t.id ORDER BY rm.release_id LIMIT 1))"
            }
            Field::ReleaseFavorite => {
                "EXISTS (SELECT 1 FROM release_membership rm \
                  JOIN release_favorite rf ON rf.release_id = rm.release_id \
                    AND rf.account_id = $1 \
                  WHERE rm.track_id = t.id)"
            }
            Field::ReleaseRating => {
                "(SELECT rr.rating FROM release_membership rm \
                  JOIN release_rating rr ON rr.release_id = rm.release_id \
                    AND rr.account_id = $1 \
                  WHERE rm.track_id = t.id ORDER BY rm.release_id LIMIT 1)"
            }
            Field::HistoryPlayCount => {
                "(SELECT count(*)::bigint FROM listening_event e \
                  WHERE e.track_id = t.id AND e.listener_namespace = 'account' \
                    AND e.listener_id = $2 AND e.qualification = 'qualified')"
            }
            Field::HistoryLastPlayed => {
                "(SELECT (EXTRACT(EPOCH FROM max(e.occurred_at)) * 1000)::bigint \
                  FROM listening_event e \
                  WHERE e.track_id = t.id AND e.listener_namespace = 'account' \
                    AND e.listener_id = $2 AND e.qualification = 'qualified')"
            }
            Field::HistoryPlayedTotal => {
                "(SELECT COALESCE(sum(e.played_ms), 0)::bigint FROM listening_event e \
                  WHERE e.track_id = t.id AND e.listener_namespace = 'account' \
                    AND e.listener_id = $2 AND e.qualification = 'qualified')"
            }
            Field::CommunityHasRating => {
                "EXISTS (SELECT 1 FROM track_rating tr \
                  JOIN account_playlist_rating_sharing sharing \
                    ON sharing.account_id = tr.account_id AND sharing.opted_in \
                  JOIN account community_account \
                    ON community_account.id = tr.account_id \
                   AND community_account.status = 'active' \
                  WHERE tr.track_id = t.id)"
            }
            Field::ReleaseTitle
            | Field::ReleaseYear
            | Field::ReleaseClassification
            | Field::ArtistName
            | Field::ArtistRole
            | Field::GenreName => return None,
        };
        Some(sql.to_owned())
    }

    fn condition(
        &mut self,
        expression: &str,
        op: CompareOp,
        values: &[Value],
        kind: ValueKind,
    ) -> String {
        match op {
            CompareOp::In | CompareOp::NotIn => {
                let list = self.list_value(kind, values);
                let equality = format!("{expression} = ANY({list})");
                if op == CompareOp::NotIn {
                    format!("NOT ({equality})")
                } else {
                    equality
                }
            }
            CompareOp::Eq | CompareOp::Ne => {
                let operator = if op == CompareOp::Eq { "=" } else { "<>" };
                match (&values[0], kind) {
                    (Value::String(value), ValueKind::String) => {
                        let placeholder = self.placeholder(BindValue::Text(value.to_lowercase()));
                        format!("lower({expression}) {operator} {placeholder}")
                    }
                    (Value::Int(value), ValueKind::Int) => {
                        let placeholder = self.placeholder(BindValue::Int(*value));
                        format!("{expression} {operator} {placeholder}")
                    }
                    (Value::Bool(value), ValueKind::Bool) => {
                        let placeholder = self.placeholder(BindValue::Bool(*value));
                        format!("{expression} {operator} {placeholder}")
                    }
                    _ => "FALSE".to_owned(),
                }
            }
            CompareOp::Lt | CompareOp::Le | CompareOp::Gt | CompareOp::Ge => {
                let operator = match op {
                    CompareOp::Lt => "<",
                    CompareOp::Le => "<=",
                    CompareOp::Gt => ">",
                    _ => ">=",
                };
                match values.first() {
                    Some(Value::Int(value)) => {
                        let placeholder = self.placeholder(BindValue::Int(*value));
                        format!("{expression} {operator} {placeholder}")
                    }
                    _ => "FALSE".to_owned(),
                }
            }
            CompareOp::Contains | CompareOp::StartsWith => {
                let Some(Value::String(value)) = values.first() else {
                    return "FALSE".to_owned();
                };
                let escaped = escape_like(value);
                let pattern = if op == CompareOp::Contains {
                    format!("%{escaped}%")
                } else {
                    format!("{escaped}%")
                };
                let placeholder = self.placeholder(BindValue::Text(pattern));
                format!("{expression} ILIKE {placeholder} ESCAPE '\\'")
            }
        }
    }

    fn list_value(&mut self, kind: ValueKind, values: &[Value]) -> String {
        debug_assert!(values.len() <= MAX_LIST);
        match kind {
            ValueKind::String => {
                let list: Vec<String> = values
                    .iter()
                    .filter_map(|value| match value {
                        Value::String(text) => Some(text.to_lowercase()),
                        _ => None,
                    })
                    .collect();
                self.placeholder(BindValue::TextList(list))
            }
            ValueKind::Int => {
                let list: Vec<i64> = values
                    .iter()
                    .filter_map(|value| match value {
                        Value::Int(number) => Some(*number),
                        _ => None,
                    })
                    .collect();
                self.placeholder(BindValue::IntList(list))
            }
            ValueKind::Bool => {
                let list: Vec<bool> = values
                    .iter()
                    .filter_map(|value| match value {
                        Value::Bool(flag) => Some(*flag),
                        _ => None,
                    })
                    .collect();
                self.placeholder(BindValue::BoolList(list))
            }
        }
    }

    fn expression(&mut self, expr: &Expr) -> String {
        match expr {
            Expr::And(left, right) => {
                format!("({} AND {})", self.expression(left), self.expression(right))
            }
            Expr::Or(left, right) => {
                format!("({} OR {})", self.expression(left), self.expression(right))
            }
            Expr::Not(inner) => format!("NOT ({})", self.expression(inner)),
            Expr::Compare {
                field, op, values, ..
            } => {
                let scope = match field {
                    Field::ReleaseTitle => Some((
                        "r.title",
                        "FROM release_membership m JOIN release r ON r.id = m.release_id",
                    )),
                    Field::ReleaseYear => Some((
                        "r.original_year",
                        "FROM release_membership m JOIN release r ON r.id = m.release_id",
                    )),
                    Field::ReleaseClassification => Some((
                        "r.classification",
                        "FROM release_membership m JOIN release r ON r.id = m.release_id",
                    )),
                    Field::ArtistName => Some((
                        "ar.display_name",
                        "FROM track_artist_credit c JOIN artist ar ON ar.id = c.artist_id",
                    )),
                    Field::ArtistRole => Some(("c.role", "FROM track_artist_credit c")),
                    Field::GenreName => Some((
                        "g.name",
                        "FROM track_genre tg JOIN genre g ON g.id = tg.genre_id",
                    )),
                    _ => None,
                };
                if let Some((column, from)) = scope {
                    let condition = self.condition(column, *op, values, field.kind());
                    format!(
                        "EXISTS (SELECT 1 {from} WHERE {} AND {condition})",
                        correlation(*field)
                    )
                } else {
                    let sql = Self::scalar(*field).unwrap_or_else(|| "NULL".to_owned());
                    self.condition(&sql, *op, values, field.kind())
                }
            }
            Expr::NullCheck { field, negated, .. } => {
                let sql = Self::scalar(*field).unwrap_or_else(|| "NULL".to_owned());
                let negation = if *negated { "NOT " } else { "" };
                format!("({sql} IS {negation}NULL)")
            }
        }
    }
}

fn correlation(field: Field) -> &'static str {
    match field {
        Field::ReleaseTitle | Field::ReleaseYear | Field::ReleaseClassification => {
            "m.track_id = t.id"
        }
        Field::ArtistName | Field::ArtistRole => "c.track_id = t.id",
        Field::GenreName => "tg.track_id = t.id",
        _ => "TRUE",
    }
}

/// Compile a program to SQL.
///
/// `after` is the exclusive keyset position; `limit` must already be validated.
#[must_use]
pub fn plan_sql(program: &Program, after: Option<&Cursor>, limit: u32) -> CompiledQuery {
    let mut builder = Builder { params: Vec::new() };
    let predicate = builder.expression(&program.root);
    let mut sql = format!(
        "SELECT t.public_id, t.title, pd.duration_ms, \
                EXISTS (SELECT 1 FROM track_favorite tf \
                        WHERE tf.track_id = t.id AND tf.account_id = $1) AS favorite, \
                t.title_key, t.id \
         FROM track t \
         LEFT JOIN media_asset pd ON pd.id = t.preferred_asset_id \
         WHERE t.retired_at IS NULL AND ({predicate})"
    );
    if let Some(cursor) = after {
        let title_placeholder = builder.placeholder(BindValue::Text(cursor.title_key.clone()));
        let id_placeholder = builder.placeholder(BindValue::Int(cursor.id));
        let _ = write!(
            sql,
            " AND (t.title_key, t.id) > ({title_placeholder}, {id_placeholder})"
        );
    }
    let limit_placeholder = builder.placeholder(BindValue::Int(i64::from(limit) + 1));
    let _ = write!(
        sql,
        " ORDER BY t.title_key ASC, t.id ASC LIMIT {limit_placeholder}"
    );
    CompiledQuery {
        sql,
        params: builder.params,
        source_len: program.source_len,
    }
}

/// One executed MQL page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MqlPage {
    /// Track rows.
    pub items: Vec<crate::store::query::TrackRow>,
    /// Cursor for the next page.
    pub next_cursor: Option<String>,
}

/// Execute a compiled program for one account.
///
/// # Errors
/// Returns [`StoreError`] for database failure or an unexpected row shape.
pub async fn execute(
    pool: &PgPool,
    account_key: i64,
    account_public: &str,
    program: &Program,
    after: Option<&Cursor>,
    limit: u32,
) -> Result<MqlPage, StoreError> {
    type Row = (sqlx::types::Uuid, String, Option<i64>, bool, String, i64);
    let compiled = plan_sql(program, after, limit);
    let mut query = sqlx::query_as::<_, Row>(sqlx::AssertSqlSafe(compiled.sql));
    // `$1` and `$2` are the server-injected account identity.
    query = query.bind(account_key).bind(account_public);
    for value in compiled.params {
        query = match value {
            BindValue::Int(number) => query.bind(number),
            BindValue::Text(text) => query.bind(text),
            BindValue::Bool(flag) => query.bind(flag),
            BindValue::TextList(list) => query.bind(list),
            BindValue::IntList(list) => query.bind(list),
            BindValue::BoolList(list) => query.bind(list),
        };
    }
    let rows: Vec<Row> = query.fetch_all(pool).await?;
    let keep = limit as usize;
    let has_more = rows.len() > keep;
    let mut items = Vec::with_capacity(rows.len().min(keep));
    let mut next_cursor = None;
    for (index, (public_id, title, duration_ms, favorite, title_key, id)) in
        rows.into_iter().enumerate()
    {
        if index == keep {
            break;
        }
        if has_more && index + 1 == keep {
            next_cursor = Some(encode_cursor(&title_key, id));
        }
        items.push(crate::store::query::TrackRow {
            public_id: PublicId::<kind::Track>::from_uuid(public_id),
            title,
            duration_ms,
            favorite,
            context: None,
        });
    }
    Ok(MqlPage { items, next_cursor })
}

/// Plan a bounded, policy-ordered candidate set for one evaluation session.
///
/// The plan selects at most `policy.max_tracks + 1` distinct canonical Tracks
/// (the base relation is the canonical Track, so Release/credit multiplicity can
/// never weight a Track twice). All literals, the account identity and the random
/// seed are bound parameters; the sort expression comes from the fixed allowlist.
#[must_use]
pub fn plan_bounded(
    program: &Program,
    policy: &crate::store::playlists::ResultPolicy,
    seed: Option<&str>,
    automatic_exclusions: bool,
) -> CompiledQuery {
    plan_bounded_inner(program, *policy, seed, automatic_exclusions, false)
}

/// Same bounded plan, with the 1-based order ordinal as a sixth selected column.
///
/// List-summary aggregation uses this to separate exactly `max_tracks` retained
/// rows from the extra row that only proves more matches exist, without changing
/// the selected duration sum or issuing a second query.
#[must_use]
pub fn plan_bounded_with_ordinal(
    program: &Program,
    policy: &crate::store::playlists::ResultPolicy,
    seed: Option<&str>,
    automatic_exclusions: bool,
) -> CompiledQuery {
    plan_bounded_inner(program, *policy, seed, automatic_exclusions, true)
}

fn plan_bounded_inner(
    program: &Program,
    policy: crate::store::playlists::ResultPolicy,
    seed: Option<&str>,
    automatic_exclusions: bool,
    with_ordinal: bool,
) -> CompiledQuery {
    use crate::store::playlists::ResultOrder;

    let mut builder = Builder { params: Vec::new() };
    let predicate = builder.expression(&program.root);
    let order = match policy.order {
        ResultOrder::TitleAsc => "t.title_key ASC, t.id ASC".to_owned(),
        ResultOrder::TitleDesc => "t.title_key DESC, t.id ASC".to_owned(),
        ResultOrder::Random => {
            let seed_placeholder =
                builder.placeholder(BindValue::Text(seed.unwrap_or_default().to_owned()));
            format!("md5({seed_placeholder} || t.public_id::text) ASC, t.id ASC")
        }
        ResultOrder::PlayCountDesc => "(SELECT count(*)::bigint FROM listening_event e \
               WHERE e.track_id = t.id AND e.listener_namespace = 'account' \
                 AND e.listener_id = $2 AND e.qualification = 'qualified') DESC, \
              t.title_key ASC, t.id ASC"
            .to_owned(),
        ResultOrder::LastPlayedDesc => "(SELECT max(e.occurred_at) FROM listening_event e \
               WHERE e.track_id = t.id AND e.listener_namespace = 'account' \
                 AND e.listener_id = $2 AND e.qualification = 'qualified') \
              DESC NULLS LAST, t.title_key ASC, t.id ASC"
            .to_owned(),
        ResultOrder::RatingDesc => "(SELECT tr.rating FROM track_rating tr \
               WHERE tr.track_id = t.id AND tr.account_id = $1) \
              DESC NULLS LAST, t.title_key ASC, t.id ASC"
            .to_owned(),
    };
    let mut sql = String::from("SELECT t.public_id, t.title, pd.duration_ms, t.title_key, t.id");
    if with_ordinal {
        let _ = write!(sql, ", ROW_NUMBER() OVER (ORDER BY {order}) AS ordinal");
    }
    sql.push_str(
        " FROM track t \
         LEFT JOIN media_asset pd ON pd.id = t.preferred_asset_id \
         WHERE t.retired_at IS NULL AND (",
    );
    sql.push_str(&predicate);
    sql.push(')');
    if automatic_exclusions {
        sql.push_str(
            " AND NOT EXISTS (SELECT 1 FROM track_dislike td \
                  WHERE td.track_id = t.id AND td.account_id = $1) \
              AND NOT EXISTS (SELECT 1 FROM track_genre tg \
                  JOIN account_genre_exclusion ge ON ge.genre_id = tg.genre_id \
                  WHERE tg.track_id = t.id AND ge.account_id = $1)",
        );
    }
    let limit_placeholder = builder.placeholder(BindValue::Int(i64::from(policy.max_tracks) + 1));
    let _ = write!(sql, " ORDER BY {order} LIMIT {limit_placeholder}");
    CompiledQuery {
        sql,
        params: builder.params,
        source_len: program.source_len,
    }
}

#[cfg(test)]
mod tests {
    use super::super::parser;
    use super::*;

    fn program(query: &str) -> Program {
        parser::parse(query).unwrap_or_else(|errors| panic!("{query}: {errors:?}"))
    }

    #[test]
    fn user_text_is_never_interpolated_and_accounts_are_server_bound() {
        let compiled = plan_sql(
            &program(
                "track.title contains 'needle' and preference.rating >= 4 and history.play_count > 0",
            ),
            None,
            25,
        );
        assert!(!compiled.sql.contains("needle"));
        assert!(
            compiled.sql.contains("$1"),
            "account key is bound: {}",
            compiled.sql
        );
        assert!(compiled.sql.contains("$2"), "listener id is bound");
        assert!(compiled.sql.contains("track_rating"));
        assert!(compiled.sql.contains("ORDER BY t.title_key ASC, t.id ASC"));
        assert_eq!(
            compiled.params,
            vec![
                BindValue::Text("%needle%".to_owned()),
                BindValue::Int(4),
                BindValue::Int(0),
                BindValue::Int(26),
            ]
        );
    }

    #[test]
    fn like_wildcards_are_escaped_so_text_cannot_widen_the_match() {
        let compiled = plan_sql(&program("track.title contains '50%_off\\\\'"), None, 10);
        assert_eq!(
            compiled.params[0],
            BindValue::Text("%50\\%\\_off\\\\%".to_owned())
        );
        assert!(compiled.sql.contains("ESCAPE"));
    }

    #[test]
    fn in_lists_compile_to_bound_arrays() {
        let compiled = plan_sql(&program("genre.name in ['Rock', 'Pop']"), None, 5);
        assert!(compiled.sql.contains("= ANY("));
        assert!(matches!(
            compiled.params.first(),
            Some(BindValue::TextList(values)) if values == &vec!["rock".to_owned(), "pop".to_owned()]
        ));
        let compiled = plan_sql(&program("release.year not in [1990, 1991]"), None, 5);
        assert!(compiled.sql.contains("NOT ("));
        assert!(matches!(
            compiled.params.first(),
            Some(BindValue::IntList(values)) if values == &vec![1990, 1991]
        ));
    }

    #[test]
    fn set_typed_fields_use_correlated_exists_subqueries() {
        for (query, fragment) in [
            ("artist.name = 'Björk'", "track_artist_credit"),
            ("artist.role = 'featured_artist'", "c.role"),
            ("release.year >= 1990", "release_membership"),
            ("genre.name = 'Rock'", "track_genre"),
        ] {
            let compiled = plan_sql(&program(query), None, 10);
            assert!(compiled.sql.contains("EXISTS"), "{query}");
            assert!(compiled.sql.contains(fragment), "{query}: {}", compiled.sql);
            assert!(
                compiled.sql.contains("c.track_id = t.id")
                    || compiled.sql.contains("m.track_id = t.id")
                    || compiled.sql.contains("tg.track_id = t.id")
            );
        }
    }

    #[test]
    fn artist_and_release_preference_fields_compile() {
        let compiled = plan_sql(
            &program("artist.preference.rating >= 4 and release.preference.favorite"),
            None,
            10,
        );
        assert!(compiled.sql.contains("artist_rating"), "{}", compiled.sql);
        assert!(
            compiled.sql.contains("release_favorite"),
            "{}",
            compiled.sql
        );

        let compiled = plan_sql(&program("release.preference.rating > 3"), None, 10);
        assert!(compiled.sql.contains("release_rating"), "{}", compiled.sql);

        let compiled = plan_sql(&program("artist.preference.favorite"), None, 10);
        assert!(compiled.sql.contains("artist_favorite"), "{}", compiled.sql);
    }

    #[test]
    fn null_semantics_are_explicit() {
        let compiled = plan_sql(&program("preference.rating is null"), None, 10);
        assert!(compiled.sql.contains("IS NULL"));
        let compiled = plan_sql(&program("quality.score is not null"), None, 10);
        assert!(compiled.sql.contains("IS NOT NULL"));
        let compiled = plan_sql(&program("asset.bitrate_kbps > 320"), None, 10);
        assert!(compiled.sql.contains("pd.bitrate_kbps >"));
    }

    #[test]
    fn cursors_round_trip_and_reject_garbage() {
        let cursor = encode_cursor("some title key", 42);
        let decoded = decode_cursor(&cursor).expect("decoded");
        assert_eq!(decoded.title_key, "some title key");
        assert_eq!(decoded.id, 42);
        assert!(decode_cursor("not base64!!").is_none());
        assert!(decode_cursor("").is_none());
        let missing_separator =
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b"no separator");
        assert!(decode_cursor(&missing_separator).is_none());
        let bad_id = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode("key\u{1f}not-a-number".as_bytes());
        assert!(decode_cursor(&bad_id).is_none());
    }

    #[test]
    fn cursor_is_applied_after_the_predicate_with_a_bound_position() {
        let cursor = Cursor {
            title_key: "key".to_owned(),
            id: 7,
        };
        let compiled = plan_sql(&program("preference.favorite"), Some(&cursor), 10);
        assert!(compiled.sql.contains("(t.title_key, t.id) > ("));
        let last = compiled.params.last().expect("limit");
        assert_eq!(last, &BindValue::Int(11));
        assert_eq!(
            compiled.params[compiled.params.len() - 3..],
            [
                BindValue::Text("key".to_owned()),
                BindValue::Int(7),
                BindValue::Int(11)
            ]
        );
    }

    #[test]
    fn deeply_nested_expressions_compile_without_renumbering_errors() {
        let compiled = plan_sql(
            &program(
                "(track.title contains 'a' or artist.name = 'b') and not (release.year < 2000)",
            ),
            None,
            10,
        );
        let highest = compiled
            .sql
            .split('$')
            .skip(1)
            .filter_map(|rest| {
                rest.chars()
                    .take_while(char::is_ascii_digit)
                    .collect::<String>()
                    .parse::<usize>()
                    .ok()
            })
            .max()
            .expect("placeholders");
        assert_eq!(highest, compiled.params.len() + 2);
    }
}
