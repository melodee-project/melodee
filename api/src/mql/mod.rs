//! Melodee Query Language (MQL) — server-owned grammar, registry and compiler.
//!
//! MQL is a bounded, typed boolean expression language over the canonical Track
//! graph and the requesting account's listener state. It is never evaluated by a
//! client: the server parses it, validates it against the versioned field registry
//! and compiles it to parameterized PostgreSQL. The account is injected by the
//! server, never by the query, so a query cannot read another account's state.
//!
//! # Grammar (`mql/1`)
//!
//! ```text
//! query      := or
//! or         := and ( "or" and )*
//! and        := unary ( "and" unary )*
//! unary      := "not" unary | primary
//! primary    := "(" query ")" | predicate
//! predicate  := field [ operator value | "is" ("null" | "not" "null") ]
//!             | boolean_field
//! operator   := "=" | "!=" | "<" | "<=" | ">" | ">="
//!             | "contains" | "starts_with" | "in" | "not" "in"
//! value      := string | number | true | false | list
//! list       := "[" ( value ("," value)* )? "]"
//! ```
//!
//! Precedence is `not` > `and` > `or`. Strings use single or double quotes with
//! `\\`, `\"`, `\'`, `\n`, `\t` escapes. Identifiers are lower-case; keywords are
//! case-insensitive. Comparison with SQL `NULL` is unknown, exactly like SQL, so
//! only `is null` / `is not null` match missing values.
//!
//! Complexity is bounded: 2,000 bytes of query, 100 AST nodes, depth 8, 100 list
//! elements and 200 characters per string literal.

pub mod compile;
pub mod parser;

pub use compile::{
    BindValue, CompiledQuery, Cursor, MqlPage, decode_cursor, encode_cursor, execute, plan_bounded,
    plan_bounded_with_ordinal, plan_sql,
};
pub use parser::{
    CompareOp, Expr, FIELDS, Field, FieldSpec, MQL_VERSION, MqlError, Program, Registry, Value,
    ValueKind, parse, registry,
};

/// The scope a registry field depends on.
#[must_use]
pub fn field_scope(field: Field) -> &'static str {
    match field {
        Field::Favorite
        | Field::Rating
        | Field::Disliked
        | Field::HistoryPlayCount
        | Field::HistoryLastPlayed
        | Field::HistoryPlayedTotal => "current_listener",
        Field::CommunityHasRating => "community",
        _ => "catalog",
    }
}

/// The cost class of a registry field.
#[must_use]
pub fn field_cost(field: Field) -> &'static str {
    match field {
        Field::HistoryPlayCount
        | Field::HistoryLastPlayed
        | Field::HistoryPlayedTotal
        | Field::CommunityHasRating => "aggregate",
        Field::ReleaseTitle
        | Field::ReleaseYear
        | Field::ReleaseClassification
        | Field::ArtistName
        | Field::ArtistRole
        | Field::GenreName
        | Field::QualityScore
        | Field::QualityEligible
        | Field::AssetFormat
        | Field::AssetBitrate => "related",
        _ => "indexed",
    }
}

/// Infer the current-listener/community/catalog inputs a parsed program needs.
///
/// The result is ordered `catalog`, `current_listener`, `community` and
/// de-duplicated so callers can plan hydration. It performs no I/O.
#[must_use]
pub fn dependency_profile(program: &Program) -> (Vec<&'static str>, &'static str) {
    fn walk(expr: &Expr, scopes: &mut Vec<&'static str>, cost: &mut usize) {
        match expr {
            Expr::And(left, right) | Expr::Or(left, right) => {
                walk(left, scopes, cost);
                walk(right, scopes, cost);
            }
            Expr::Not(inner) => walk(inner, scopes, cost),
            Expr::Compare { field, .. } | Expr::NullCheck { field, .. } => {
                let scope = field_scope(*field);
                if !scopes.contains(&scope) {
                    scopes.push(scope);
                }
                let field_cost = match field_cost(*field) {
                    "aggregate" => 3,
                    "related" => 2,
                    _ => 1,
                };
                *cost = (*cost).max(field_cost);
            }
        }
    }
    let mut scopes = Vec::new();
    let mut cost = 1;
    walk(&program.root, &mut scopes, &mut cost);
    scopes.sort_by_key(|scope| match *scope {
        "catalog" => 0,
        "current_listener" => 1,
        _ => 2,
    });
    let cost = match cost {
        3 => "aggregate",
        2 => "related",
        _ => "indexed",
    };
    (scopes, cost)
}

/// Maximum query length in bytes.
pub const MAX_QUERY_BYTES: usize = 2_000;
/// Maximum AST nodes.
pub const MAX_NODES: usize = 100;
/// Maximum nesting depth.
pub const MAX_DEPTH: usize = 8;
/// Maximum list elements.
pub const MAX_LIST: usize = 100;
/// Maximum string literal length in characters.
pub const MAX_STRING_CHARS: usize = 200;
