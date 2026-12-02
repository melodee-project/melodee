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
    BindValue, CompiledQuery, Cursor, MqlPage, decode_cursor, encode_cursor, execute, plan_sql,
};
pub use parser::{
    CompareOp, Expr, FIELDS, Field, FieldSpec, MQL_VERSION, MqlError, Program, Registry, Value,
    ValueKind, parse, registry,
};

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
