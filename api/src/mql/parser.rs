//! MQL lexer, typed registry and parser.

use serde::Serialize;

use super::{MAX_DEPTH, MAX_LIST, MAX_NODES, MAX_QUERY_BYTES, MAX_STRING_CHARS};

/// Published MQL version.
pub const MQL_VERSION: &str = "mql/1";

/// A value type in the registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueKind {
    /// Text.
    String,
    /// 64-bit integer.
    Int,
    /// Boolean.
    Bool,
}

/// One registry entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct FieldSpec {
    /// Canonical field name.
    pub name: &'static str,
    /// Value type.
    pub kind: ValueKind,
    /// Whether the field can be missing (`is null` is meaningful).
    pub nullable: bool,
    /// Dependency scope: `catalog`, `current_listener` or `community`.
    pub scope: &'static str,
    /// Cost class: indexed, related or aggregate.
    pub cost: &'static str,
    /// Whether the fixed result-order allowlist uses this field.
    pub sortable: bool,
    /// One-line semantics.
    pub description: &'static str,
}

/// The versioned web-facing registry.
pub const FIELDS: [FieldSpec; 23] = [
    FieldSpec {
        name: "track.title",
        kind: ValueKind::String,
        nullable: false,
        scope: "catalog",
        cost: "indexed",
        sortable: true,
        description: "Canonical Track title, case-insensitive.",
    },
    FieldSpec {
        name: "track.duration_ms",
        kind: ValueKind::Int,
        nullable: true,
        scope: "catalog",
        cost: "related",
        sortable: false,
        description: "Preferred asset duration; null when unknown.",
    },
    FieldSpec {
        name: "release.title",
        kind: ValueKind::String,
        nullable: false,
        scope: "catalog",
        cost: "related",
        sortable: false,
        description: "Title of any Release containing the Track.",
    },
    FieldSpec {
        name: "release.year",
        kind: ValueKind::Int,
        nullable: false,
        scope: "catalog",
        cost: "related",
        sortable: false,
        description: "Original year of any containing Release.",
    },
    FieldSpec {
        name: "release.classification",
        kind: ValueKind::String,
        nullable: false,
        scope: "catalog",
        cost: "related",
        sortable: false,
        description: "studio, ep, single, live, compilation, remix, soundtrack, original_cast, classical, spoken_word or other.",
    },
    FieldSpec {
        name: "artist.name",
        kind: ValueKind::String,
        nullable: false,
        scope: "catalog",
        cost: "related",
        sortable: false,
        description: "Display name of any structured Artist credit on the Track.",
    },
    FieldSpec {
        name: "artist.role",
        kind: ValueKind::String,
        nullable: false,
        scope: "catalog",
        cost: "related",
        sortable: false,
        description: "Any structured credit role on the Track (primary_artist, featured_artist, composer, …).",
    },
    FieldSpec {
        name: "genre.name",
        kind: ValueKind::String,
        nullable: false,
        scope: "catalog",
        cost: "related",
        sortable: false,
        description: "Canonical genre name from the closed registry.",
    },
    FieldSpec {
        name: "quality.score",
        kind: ValueKind::Int,
        nullable: true,
        scope: "catalog",
        cost: "related",
        sortable: false,
        description: "Current combined MQS/AQS score; null when no assessment exists.",
    },
    FieldSpec {
        name: "quality.eligible",
        kind: ValueKind::Bool,
        nullable: true,
        scope: "catalog",
        cost: "related",
        sortable: false,
        description: "Current assessment eligibility; null when no assessment exists.",
    },
    FieldSpec {
        name: "asset.format",
        kind: ValueKind::String,
        nullable: true,
        scope: "catalog",
        cost: "related",
        sortable: false,
        description: "Preferred asset media format; null when no preferred asset.",
    },
    FieldSpec {
        name: "asset.bitrate_kbps",
        kind: ValueKind::Int,
        nullable: true,
        scope: "catalog",
        cost: "related",
        sortable: false,
        description: "Preferred asset measured bitrate; null when unknown.",
    },
    FieldSpec {
        name: "preference.favorite",
        kind: ValueKind::Bool,
        nullable: false,
        scope: "current_listener",
        cost: "indexed",
        sortable: false,
        description: "The requesting account's favorite fact.",
    },
    FieldSpec {
        name: "preference.rating",
        kind: ValueKind::Int,
        nullable: true,
        scope: "current_listener",
        cost: "indexed",
        sortable: true,
        description: "The requesting account's rating (1–5); null when unrated.",
    },
    FieldSpec {
        name: "preference.disliked",
        kind: ValueKind::Bool,
        nullable: false,
        scope: "current_listener",
        cost: "indexed",
        sortable: false,
        description: "The requesting account's dislike fact.",
    },
    FieldSpec {
        name: "artist.preference.favorite",
        kind: ValueKind::Bool,
        nullable: false,
        scope: "current_listener",
        cost: "indexed",
        sortable: false,
        description: "Whether the Track's credited Artist is favorited by the requesting account.",
    },
    FieldSpec {
        name: "artist.preference.rating",
        kind: ValueKind::Int,
        nullable: true,
        scope: "current_listener",
        cost: "indexed",
        sortable: true,
        description: "The requesting account's rating of the Track's credited Artist (1–5); null when unrated.",
    },
    FieldSpec {
        name: "release.preference.favorite",
        kind: ValueKind::Bool,
        nullable: false,
        scope: "current_listener",
        cost: "indexed",
        sortable: false,
        description: "Whether a Release containing the Track is favorited by the requesting account.",
    },
    FieldSpec {
        name: "release.preference.rating",
        kind: ValueKind::Int,
        nullable: true,
        scope: "current_listener",
        cost: "indexed",
        sortable: true,
        description: "The requesting account's rating of a Release containing the Track (1–5); null when unrated.",
    },
    FieldSpec {
        name: "history.play_count",
        kind: ValueKind::Int,
        nullable: false,
        scope: "current_listener",
        cost: "aggregate",
        sortable: true,
        description: "Qualified plays by the requesting account.",
    },
    FieldSpec {
        name: "history.last_played_ms",
        kind: ValueKind::Int,
        nullable: true,
        scope: "current_listener",
        cost: "aggregate",
        sortable: true,
        description: "Last qualified play instant for the requesting account.",
    },
    FieldSpec {
        name: "history.played_total_ms",
        kind: ValueKind::Int,
        nullable: false,
        scope: "current_listener",
        cost: "aggregate",
        sortable: false,
        description: "Total qualified played milliseconds for the requesting account.",
    },
    FieldSpec {
        name: "community.has_rating",
        kind: ValueKind::Bool,
        nullable: false,
        scope: "community",
        cost: "aggregate",
        sortable: false,
        description: "At least one current positive rating by an active, opted-in account.",
    },
];
/// The registry as a serializable document.
#[must_use]
pub fn registry() -> Registry {
    Registry {
        version: MQL_VERSION,
        fields: FIELDS,
    }
}

/// Registry document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Registry {
    /// MQL version.
    pub version: &'static str,
    /// Fields.
    pub fields: [FieldSpec; 23],
}

/// A registered field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// `track.title`
    TrackTitle,
    /// `track.duration_ms`
    TrackDurationMs,
    /// `release.title`
    ReleaseTitle,
    /// `release.year`
    ReleaseYear,
    /// `release.classification`
    ReleaseClassification,
    /// `artist.name`
    ArtistName,
    /// `artist.role`
    ArtistRole,
    /// `genre.name`
    GenreName,
    /// `quality.score`
    QualityScore,
    /// `quality.eligible`
    QualityEligible,
    /// `asset.format`
    AssetFormat,
    /// `asset.bitrate_kbps`
    AssetBitrate,
    /// `preference.favorite`
    Favorite,
    /// `preference.rating`
    Rating,
    /// `preference.disliked`
    Disliked,
    /// `artist.preference.favorite`
    ArtistFavorite,
    /// `artist.preference.rating`
    ArtistRating,
    /// `release.preference.favorite`
    ReleaseFavorite,
    /// `release.preference.rating`
    ReleaseRating,
    /// `history.play_count`
    HistoryPlayCount,
    /// `history.last_played_ms`
    HistoryLastPlayed,
    /// `history.played_total_ms`
    HistoryPlayedTotal,
    /// `community.has_rating`
    CommunityHasRating,
}

impl Field {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "track.title" => Self::TrackTitle,
            "track.duration_ms" => Self::TrackDurationMs,
            "release.title" => Self::ReleaseTitle,
            "release.year" => Self::ReleaseYear,
            "release.classification" => Self::ReleaseClassification,
            "artist.name" => Self::ArtistName,
            "artist.role" => Self::ArtistRole,
            "genre.name" => Self::GenreName,
            "quality.score" => Self::QualityScore,
            "quality.eligible" => Self::QualityEligible,
            "asset.format" => Self::AssetFormat,
            "asset.bitrate_kbps" => Self::AssetBitrate,
            "preference.favorite" => Self::Favorite,
            "preference.rating" => Self::Rating,
            "preference.disliked" => Self::Disliked,
            "artist.preference.favorite" => Self::ArtistFavorite,
            "artist.preference.rating" => Self::ArtistRating,
            "release.preference.favorite" => Self::ReleaseFavorite,
            "release.preference.rating" => Self::ReleaseRating,
            "history.play_count" => Self::HistoryPlayCount,
            "history.last_played_ms" => Self::HistoryLastPlayed,
            "history.played_total_ms" => Self::HistoryPlayedTotal,
            "community.has_rating" => Self::CommunityHasRating,
            _ => return None,
        })
    }

    /// Registry specification.
    #[must_use]
    pub fn spec(self) -> FieldSpec {
        let index = FIELDS
            .iter()
            .position(|field| Field::from_name(field.name) == Some(self))
            .unwrap_or(0);
        FIELDS[index]
    }

    /// Value type.
    #[must_use]
    pub fn kind(self) -> ValueKind {
        self.spec().kind
    }

    /// Whether missing values are meaningful.
    #[must_use]
    pub fn nullable(self) -> bool {
        self.spec().nullable
    }

    /// Stable field name.
    #[must_use]
    pub fn name(self) -> &'static str {
        self.spec().name
    }
}

/// A comparison operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareOp {
    /// `=`
    Eq,
    /// `!=`
    Ne,
    /// `<`
    Lt,
    /// `<=`
    Le,
    /// `>`
    Gt,
    /// `>=`
    Ge,
    /// `contains`
    Contains,
    /// `starts_with`
    StartsWith,
    /// `in`
    In,
    /// `not in`
    NotIn,
}

impl CompareOp {
    /// Stable operator spelling for error messages.
    #[must_use]
    pub fn spelling(self) -> &'static str {
        match self {
            Self::Eq => "=",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::Contains => "contains",
            Self::StartsWith => "starts_with",
            Self::In => "in",
            Self::NotIn => "not in",
        }
    }

    fn allowed_for(kind: ValueKind) -> &'static [CompareOp] {
        match kind {
            ValueKind::String => &[
                CompareOp::Eq,
                CompareOp::Ne,
                CompareOp::Contains,
                CompareOp::StartsWith,
                CompareOp::In,
                CompareOp::NotIn,
            ],
            ValueKind::Int => &[
                CompareOp::Eq,
                CompareOp::Ne,
                CompareOp::Lt,
                CompareOp::Le,
                CompareOp::Gt,
                CompareOp::Ge,
                CompareOp::In,
                CompareOp::NotIn,
            ],
            ValueKind::Bool => &[
                CompareOp::Eq,
                CompareOp::Ne,
                CompareOp::In,
                CompareOp::NotIn,
            ],
        }
    }
}

/// A literal value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// Text literal.
    String(String),
    /// Integer literal.
    Int(i64),
    /// Boolean literal.
    Bool(bool),
}

impl Value {
    /// Value type.
    #[must_use]
    pub fn kind(&self) -> ValueKind {
        match self {
            Self::String(_) => ValueKind::String,
            Self::Int(_) => ValueKind::Int,
            Self::Bool(_) => ValueKind::Bool,
        }
    }
}

/// A parsed, validated expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    /// Conjunction.
    And(Box<Self>, Box<Self>),
    /// Disjunction.
    Or(Box<Self>, Box<Self>),
    /// Negation.
    Not(Box<Self>),
    /// Typed comparison.
    Compare {
        /// Field.
        field: Field,
        /// Operator.
        op: CompareOp,
        /// Values (one, or many for `in`).
        values: Vec<Value>,
        /// Source start byte.
        start: usize,
        /// Source end byte.
        end: usize,
    },
    /// Null check.
    NullCheck {
        /// Field.
        field: Field,
        /// Whether the check is negated (`is not null`).
        negated: bool,
        /// Source start byte.
        start: usize,
        /// Source end byte.
        end: usize,
    },
}

impl Expr {
    fn node_count(&self) -> usize {
        1 + match self {
            Self::And(left, right) | Self::Or(left, right) => {
                left.node_count() + right.node_count()
            }
            Self::Not(inner) => inner.node_count(),
            Self::Compare { .. } | Self::NullCheck { .. } => 0,
        }
    }
}

/// A validated query program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    /// Root expression.
    pub root: Expr,
    /// Source byte length.
    pub source_len: usize,
    /// AST node count.
    pub nodes: usize,
}

impl Program {
    /// Version of this program.
    #[must_use]
    pub fn version(&self) -> &'static str {
        MQL_VERSION
    }
}

/// A stable validation error with a source range (UTF-8 byte offsets).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MqlError {
    /// Stable machine code.
    pub code: &'static str,
    /// Human-readable message.
    pub message: String,
    /// Start byte offset (inclusive).
    pub start: usize,
    /// End byte offset (exclusive).
    pub end: usize,
}

impl MqlError {
    fn new(code: &'static str, message: impl Into<String>, start: usize, end: usize) -> Self {
        Self {
            code,
            message: message.into(),
            start,
            end,
        }
    }
}

/// Parse and validate an MQL query.
///
/// # Errors
/// Returns every validation error discovered before the first unrecoverable token
/// boundary. A query with any error is not executable.
pub fn parse(query: &str) -> Result<Program, Vec<MqlError>> {
    if query.len() > MAX_QUERY_BYTES {
        return Err(vec![MqlError::new(
            "query_too_long",
            format!("query must be at most {MAX_QUERY_BYTES} bytes"),
            0,
            query.len(),
        )]);
    }
    let tokens = lex(query)?;
    let mut parser = Parser {
        tokens,
        position: 0,
        nodes: 0,
    };
    let root = parser.parse_or(0)?;
    let Some(token) = parser.peek() else {
        return Err(vec![MqlError::new(
            "unexpected_end",
            "query ended before a complete expression",
            query.len(),
            query.len(),
        )]);
    };
    if token.kind != TokenKind::End {
        return Err(vec![MqlError::new(
            "unexpected_token",
            format!("unexpected token {}", token.describe()),
            token.start,
            token.end,
        )]);
    }
    let nodes = root.node_count();
    if nodes > MAX_NODES {
        return Err(vec![MqlError::new(
            "query_too_complex",
            format!("query must contain at most {MAX_NODES} nodes"),
            0,
            query.len(),
        )]);
    }
    Ok(Program {
        root,
        source_len: query.len(),
        nodes,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TokenKind {
    Ident,
    String,
    Number,
    True,
    False,
    Null,
    And,
    Or,
    Not,
    In,
    Contains,
    StartsWith,
    Is,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Comma,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    End,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Token {
    kind: TokenKind,
    text: String,
    start: usize,
    end: usize,
}

impl Token {
    fn describe(&self) -> String {
        match self.kind {
            TokenKind::End => "end of query".to_owned(),
            _ => format!("{:?}", self.text),
        }
    }
}

fn push_token(tokens: &mut Vec<Token>, kind: TokenKind, text: String, start: usize, end: usize) {
    tokens.push(Token {
        kind,
        text,
        start,
        end,
    });
}

// The lexer is a single explicit byte scanner: splitting it into per-token
// helpers would obscure the position accounting that validation errors depend on.
#[allow(clippy::too_many_lines)]
fn lex(query: &str) -> Result<Vec<Token>, Vec<MqlError>> {
    let bytes = query.as_bytes();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte.is_ascii_whitespace() {
            index += 1;
            continue;
        }
        let start = index;
        if byte == b'(' {
            push_token(
                &mut tokens,
                TokenKind::LParen,
                "(".to_owned(),
                start,
                index + 1,
            );
            index += 1;
            continue;
        }
        if byte == b')' {
            push_token(
                &mut tokens,
                TokenKind::RParen,
                ")".to_owned(),
                start,
                index + 1,
            );
            index += 1;
            continue;
        }
        if byte == b'[' {
            push_token(
                &mut tokens,
                TokenKind::LBracket,
                "[".to_owned(),
                start,
                index + 1,
            );
            index += 1;
            continue;
        }
        if byte == b']' {
            push_token(
                &mut tokens,
                TokenKind::RBracket,
                "]".to_owned(),
                start,
                index + 1,
            );
            index += 1;
            continue;
        }
        if byte == b',' {
            push_token(
                &mut tokens,
                TokenKind::Comma,
                ",".to_owned(),
                start,
                index + 1,
            );
            index += 1;
            continue;
        }
        if byte == b'=' {
            push_token(&mut tokens, TokenKind::Eq, "=".to_owned(), start, index + 1);
            index += 1;
            continue;
        }
        if byte == b'!' {
            if bytes.get(index + 1) == Some(&b'=') {
                push_token(
                    &mut tokens,
                    TokenKind::Ne,
                    "!=".to_owned(),
                    start,
                    index + 2,
                );
                index += 2;
                continue;
            }
            return Err(vec![MqlError::new(
                "unexpected_character",
                "expected != after !",
                start,
                index + 1,
            )]);
        }
        if byte == b'<' {
            if bytes.get(index + 1) == Some(&b'=') {
                push_token(
                    &mut tokens,
                    TokenKind::Le,
                    "<=".to_owned(),
                    start,
                    index + 2,
                );
                index += 2;
            } else {
                push_token(&mut tokens, TokenKind::Lt, "<".to_owned(), start, index + 1);
                index += 1;
            }
            continue;
        }
        if byte == b'>' {
            if bytes.get(index + 1) == Some(&b'=') {
                push_token(
                    &mut tokens,
                    TokenKind::Ge,
                    ">=".to_owned(),
                    start,
                    index + 2,
                );
                index += 2;
            } else {
                push_token(&mut tokens, TokenKind::Gt, ">".to_owned(), start, index + 1);
                index += 1;
            }
            continue;
        }
        if byte == b'"' || byte == b'\'' {
            let quote = byte;
            index += 1;
            let mut value = String::new();
            let mut closed = false;
            while index < bytes.len() {
                let current = bytes[index];
                if current == quote {
                    closed = true;
                    index += 1;
                    break;
                }
                if current == b'\\' {
                    let Some(escaped) = bytes.get(index + 1).copied() else {
                        return Err(vec![MqlError::new(
                            "unterminated_string",
                            "string escape at end of query",
                            start,
                            index + 1,
                        )]);
                    };
                    let replacement = match escaped {
                        b'n' => '\n',
                        b't' => '\t',
                        b'\\' => '\\',
                        b'"' => '"',
                        b'\'' => '\'',
                        other => {
                            return Err(vec![MqlError::new(
                                "invalid_escape",
                                format!("unsupported escape \\{}", char::from(other)),
                                index,
                                index + 2,
                            )]);
                        }
                    };
                    value.push(replacement);
                    index += 2;
                    continue;
                }
                let Some(character) = query[index..].chars().next() else {
                    break;
                };
                value.push(character);
                index += character.len_utf8();
            }
            if !closed {
                return Err(vec![MqlError::new(
                    "unterminated_string",
                    "string literal is not closed",
                    start,
                    bytes.len(),
                )]);
            }
            if value.chars().count() > MAX_STRING_CHARS {
                return Err(vec![MqlError::new(
                    "string_too_long",
                    format!("string literals must be at most {MAX_STRING_CHARS} characters"),
                    start,
                    index,
                )]);
            }
            push_token(&mut tokens, TokenKind::String, value, start, index);
            continue;
        }
        if byte.is_ascii_digit()
            || (byte == b'-' && bytes.get(index + 1).is_some_and(u8::is_ascii_digit))
        {
            let mut end = index + 1;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            let text = &query[start..end];
            if text.parse::<i64>().is_err() {
                return Err(vec![MqlError::new(
                    "invalid_number",
                    "integer literal is out of range",
                    start,
                    end,
                )]);
            }
            push_token(&mut tokens, TokenKind::Number, text.to_owned(), start, end);
            index = end;
            continue;
        }
        if byte.is_ascii_alphabetic() || byte == b'_' {
            let mut end = index + 1;
            while end < bytes.len()
                && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_' || bytes[end] == b'.')
            {
                end += 1;
            }
            let text = &query[start..end];
            let lower = text.to_ascii_lowercase();
            let kind = match lower.as_str() {
                "and" => TokenKind::And,
                "or" => TokenKind::Or,
                "not" => TokenKind::Not,
                "in" => TokenKind::In,
                "contains" => TokenKind::Contains,
                "starts_with" => TokenKind::StartsWith,
                "is" => TokenKind::Is,
                "true" => TokenKind::True,
                "false" => TokenKind::False,
                "null" => TokenKind::Null,
                _ => TokenKind::Ident,
            };
            push_token(&mut tokens, kind, text.to_owned(), start, end);
            index = end;
            continue;
        }
        return Err(vec![MqlError::new(
            "unexpected_character",
            format!("unexpected character {}", char::from(byte)),
            start,
            index + 1,
        )]);
    }
    push_token(
        &mut tokens,
        TokenKind::End,
        String::new(),
        bytes.len(),
        bytes.len(),
    );
    Ok(tokens)
}

struct Parser {
    tokens: Vec<Token>,
    position: usize,
    nodes: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.position)
    }

    fn advance(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.position).cloned();
        if token.is_some() {
            self.position += 1;
        }
        token
    }

    fn expect(&mut self, kind: TokenKind, message: &'static str) -> Result<Token, Vec<MqlError>> {
        let Some(token) = self.peek().cloned() else {
            let end = self.tokens.last().map_or(0, |token| token.end);
            return Err(vec![MqlError::new("unexpected_end", message, end, end)]);
        };
        if token.kind == kind {
            self.position += 1;
            Ok(token)
        } else {
            Err(vec![MqlError::new(
                "unexpected_token",
                format!("{message}: found {}", token.describe()),
                token.start,
                token.end,
            )])
        }
    }

    fn parse_or(&mut self, depth: usize) -> Result<Expr, Vec<MqlError>> {
        self.check_depth(depth)?;
        let mut left = self.parse_and(depth + 1)?;
        while self.peek().is_some_and(|token| token.kind == TokenKind::Or) {
            self.advance();
            let right = self.parse_and(depth + 1)?;
            left = Expr::Or(Box::new(left), Box::new(right));
            self.count_node()?;
        }
        Ok(left)
    }

    fn parse_and(&mut self, depth: usize) -> Result<Expr, Vec<MqlError>> {
        self.check_depth(depth)?;
        let mut left = self.parse_unary(depth + 1)?;
        while self
            .peek()
            .is_some_and(|token| token.kind == TokenKind::And)
        {
            self.advance();
            let right = self.parse_unary(depth + 1)?;
            left = Expr::And(Box::new(left), Box::new(right));
            self.count_node()?;
        }
        Ok(left)
    }

    fn parse_unary(&mut self, depth: usize) -> Result<Expr, Vec<MqlError>> {
        self.check_depth(depth)?;
        if self
            .peek()
            .is_some_and(|token| token.kind == TokenKind::Not)
        {
            self.advance();
            let inner = self.parse_unary(depth + 1)?;
            self.count_node()?;
            return Ok(Expr::Not(Box::new(inner)));
        }
        self.parse_primary(depth + 1)
    }

    // One explicit predicate parser keeps the operator/type/precedence rules in
    // one place; position reporting for each error is part of the contract.
    #[allow(clippy::too_many_lines)]
    fn parse_primary(&mut self, depth: usize) -> Result<Expr, Vec<MqlError>> {
        self.check_depth(depth)?;
        let Some(token) = self.peek().cloned() else {
            return Err(vec![MqlError::new(
                "unexpected_end",
                "expected an expression",
                0,
                0,
            )]);
        };
        if token.kind == TokenKind::LParen {
            self.advance();
            let inner = self.parse_or(depth + 1)?;
            self.expect(TokenKind::RParen, "expected )")?;
            return Ok(inner);
        }
        if token.kind != TokenKind::Ident {
            return Err(vec![MqlError::new(
                "expected_field",
                format!("expected a field name, found {}", token.describe()),
                token.start,
                token.end,
            )]);
        }
        self.advance();
        let Some(field) = Field::from_name(&token.text.to_ascii_lowercase()) else {
            return Err(vec![MqlError::new(
                "unknown_field",
                format!("unknown MQL field {:?}", token.text),
                token.start,
                token.end,
            )]);
        };
        self.count_node()?;
        let kind = field.kind();

        // Bare boolean field means `field = true`.
        let next = self.peek().cloned();
        let Some(next) = next else {
            return Err(vec![MqlError::new(
                "unexpected_end",
                "expected an operator",
                token.end,
                token.end,
            )]);
        };
        if kind == ValueKind::Bool
            && !matches!(
                next.kind,
                TokenKind::Eq | TokenKind::Ne | TokenKind::In | TokenKind::Is
            )
        {
            return Ok(Expr::Compare {
                field,
                op: CompareOp::Eq,
                values: vec![Value::Bool(true)],
                start: token.start,
                end: token.end,
            });
        }

        let mut operator_consumed = false;
        let (op, op_end) = match next.kind {
            TokenKind::Eq => (CompareOp::Eq, next.end),
            TokenKind::Ne => (CompareOp::Ne, next.end),
            TokenKind::Lt => (CompareOp::Lt, next.end),
            TokenKind::Le => (CompareOp::Le, next.end),
            TokenKind::Gt => (CompareOp::Gt, next.end),
            TokenKind::Ge => (CompareOp::Ge, next.end),
            TokenKind::Contains => (CompareOp::Contains, next.end),
            TokenKind::StartsWith => (CompareOp::StartsWith, next.end),
            TokenKind::In => (CompareOp::In, next.end),
            TokenKind::Is => {
                self.advance();
                let negative = self
                    .peek()
                    .is_some_and(|token| token.kind == TokenKind::Not);
                if negative {
                    self.advance();
                }
                let null = self.expect(TokenKind::Null, "expected null after is")?;
                if !field.nullable() {
                    return Err(vec![MqlError::new(
                        "not_nullable",
                        format!("{} is never null", field.name()),
                        token.start,
                        null.end,
                    )]);
                }
                return Ok(Expr::NullCheck {
                    field,
                    negated: negative,
                    start: token.start,
                    end: null.end,
                });
            }
            TokenKind::Not => {
                operator_consumed = true;
                self.advance();
                let in_token = self.expect(TokenKind::In, "expected in after not")?;
                (CompareOp::NotIn, in_token.end)
            }
            _ => {
                return Err(vec![MqlError::new(
                    "expected_operator",
                    format!(
                        "expected an operator after {}, found {}",
                        field.name(),
                        next.describe()
                    ),
                    next.start,
                    next.end,
                )]);
            }
        };
        if !operator_consumed {
            self.advance();
        }
        if !CompareOp::allowed_for(kind).contains(&op) {
            return Err(vec![MqlError::new(
                "operator_not_supported",
                format!(
                    "operator {} is not supported for {} ({:?})",
                    op.spelling(),
                    field.name(),
                    kind
                ),
                token.start,
                op_end,
            )]);
        }
        let values = if op == CompareOp::In || op == CompareOp::NotIn {
            let open = self.expect(TokenKind::LBracket, "expected [ after in")?;
            let mut values = Vec::new();
            if self
                .peek()
                .is_some_and(|token| token.kind == TokenKind::RBracket)
            {
                let close = self.advance().expect("closing bracket");
                return Err(vec![MqlError::new(
                    "empty_list",
                    "in list must contain at least one value",
                    open.start,
                    close.end,
                )]);
            }
            loop {
                let value = self.parse_value(kind, field)?;
                values.push(value);
                if values.len() > MAX_LIST {
                    return Err(vec![MqlError::new(
                        "list_too_long",
                        format!("in list must contain at most {MAX_LIST} values"),
                        open.start,
                        self.peek().map_or(open.end, |token| token.end),
                    )]);
                }
                if self
                    .peek()
                    .is_some_and(|token| token.kind == TokenKind::Comma)
                {
                    self.advance();
                    continue;
                }
                break;
            }
            self.expect(TokenKind::RBracket, "expected ] after list")?;
            values
        } else {
            vec![self.parse_value(kind, field)?]
        };
        let end = self
            .tokens
            .get(self.position.saturating_sub(1))
            .map_or(op_end, |token| token.end);
        Ok(Expr::Compare {
            field,
            op,
            values,
            start: token.start,
            end,
        })
    }

    fn parse_value(&mut self, kind: ValueKind, field: Field) -> Result<Value, Vec<MqlError>> {
        let Some(token) = self.advance() else {
            return Err(vec![MqlError::new(
                "unexpected_end",
                "expected a value",
                0,
                0,
            )]);
        };
        if token.kind == TokenKind::End {
            return Err(vec![MqlError::new(
                "unexpected_end",
                "expected a value",
                token.start,
                token.end,
            )]);
        }
        let value = match (kind, token.kind) {
            (ValueKind::String, TokenKind::String) => Value::String(token.text),
            (ValueKind::Int, TokenKind::Number) => {
                Value::Int(token.text.parse::<i64>().map_err(|_| {
                    vec![MqlError::new(
                        "invalid_number",
                        "invalid integer",
                        token.start,
                        token.end,
                    )]
                })?)
            }
            (ValueKind::Bool, TokenKind::True) => Value::Bool(true),
            (ValueKind::Bool, TokenKind::False) => Value::Bool(false),
            _ => {
                return Err(vec![MqlError::new(
                    "type_mismatch",
                    format!(
                        "{} expects a {} value, found {}",
                        field.name(),
                        match kind {
                            ValueKind::String => "string",
                            ValueKind::Int => "integer",
                            ValueKind::Bool => "boolean",
                        },
                        token.describe()
                    ),
                    token.start,
                    token.end,
                )]);
            }
        };
        Ok(value)
    }

    fn count_node(&mut self) -> Result<(), Vec<MqlError>> {
        self.nodes += 1;
        if self.nodes > MAX_NODES {
            let end = self.peek().map_or(0, |token| token.start);
            return Err(vec![MqlError::new(
                "query_too_complex",
                format!("query must contain at most {MAX_NODES} nodes"),
                end,
                end,
            )]);
        }
        Ok(())
    }

    fn check_depth(&self, depth: usize) -> Result<(), Vec<MqlError>> {
        if depth > MAX_DEPTH {
            let end = self.peek().map_or(0, |token| token.start);
            return Err(vec![MqlError::new(
                "query_too_deep",
                format!("query nesting must be at most {MAX_DEPTH}"),
                end,
                end,
            )]);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(query: &str) -> Expr {
        parse(query)
            .unwrap_or_else(|errors| panic!("{query}: {errors:?}"))
            .root
    }

    #[test]
    fn parses_typed_comparisons_strings_and_precedence() {
        let expr = root(
            "track.title contains \"Love\" or artist.name = 'Björk' and not preference.disliked",
        );
        match expr {
            Expr::Or(left, right) => {
                assert!(matches!(
                    *left,
                    Expr::Compare {
                        field: Field::TrackTitle,
                        op: CompareOp::Contains,
                        ..
                    }
                ));
                assert!(matches!(*right, Expr::And(..)));
            }
            other => panic!("{other:?}"),
        }
        let expr = root("not (track.title starts_with 'A' and genre.name = \"Rock\")");
        assert!(matches!(expr, Expr::Not(_)));
    }

    #[test]
    fn string_escapes_and_unicode_are_preserved() {
        let Expr::Compare { values, .. } =
            root("track.title = \"Bob\\\"s \\'song\\' \\n second \\t line\"")
        else {
            panic!()
        };
        assert_eq!(
            values,
            vec![Value::String("Bob\"s 'song' \n second \t line".to_owned())]
        );
        let Expr::Compare { values, .. } = root("artist.name = 'Sigur Rós'") else {
            panic!()
        };
        assert_eq!(values, vec![Value::String("Sigur Rós".to_owned())]);
        let Expr::Compare { values, .. } = root("track.duration_ms >= 180000") else {
            panic!()
        };
        assert_eq!(values, vec![Value::Int(180_000)]);
    }

    #[test]
    fn null_checks_and_boolean_bare_fields() {
        assert!(matches!(
            root("preference.rating is null"),
            Expr::NullCheck { negated: false, .. }
        ));
        assert!(matches!(
            root("quality.score is not null"),
            Expr::NullCheck { negated: true, .. }
        ));
        assert!(matches!(
            root("preference.favorite"),
            Expr::Compare {
                op: CompareOp::Eq,
                values,
                ..
            } if values == vec![Value::Bool(true)]
        ));
        assert!(matches!(root("not preference.disliked"), Expr::Not(_)));
    }

    #[test]
    fn in_lists_and_not_in() {
        let Expr::Compare { op, values, .. } = root("genre.name in ['Rock', 'Pop', 'Jazz']") else {
            panic!()
        };
        assert_eq!(op, CompareOp::In);
        assert_eq!(values.len(), 3);
        let Expr::Compare { op, .. } = root("release.year not in [1990, 1991]") else {
            panic!()
        };
        assert_eq!(op, CompareOp::NotIn);
    }

    #[test]
    fn errors_carry_positions_and_stable_codes() {
        let err = parse("track.title =").expect_err("incomplete");
        assert_eq!(err[0].code, "unexpected_end");
        assert_eq!(
            parse("unknown.field = 1").expect_err("unknown")[0].code,
            "unknown_field"
        );
        let mismatch = parse("track.title = 5").expect_err("type");
        assert_eq!(mismatch[0].code, "type_mismatch");
        assert_eq!(mismatch[0].start, 14);
        assert_eq!(
            parse("track.title contains 5").expect_err("type")[0].code,
            "type_mismatch"
        );
        assert_eq!(
            parse("track.title < 'x'").expect_err("op")[0].code,
            "operator_not_supported"
        );
        assert_eq!(
            parse("genre.name in []").expect_err("empty")[0].code,
            "empty_list"
        );
        assert_eq!(
            parse("track.title = \"unterminated").expect_err("str")[0].code,
            "unterminated_string"
        );
        assert_eq!(
            parse("track.title = \"bad\\q\"").expect_err("escape")[0].code,
            "invalid_escape"
        );
        assert_eq!(
            parse("preference.favorite is null").expect_err("notnull")[0].code,
            "not_nullable"
        );
        assert_eq!(
            parse("track.title = 'a' 'b'").expect_err("trailing")[0].code,
            "unexpected_token"
        );
        assert_eq!(
            parse("(((((((((track.title = 'a')))))))))").expect_err("deep")[0].code,
            "query_too_deep"
        );
        assert_eq!(
            parse(&"track.title = 'a' or ".repeat(60)).expect_err("long")[0].code,
            "query_too_complex"
        );
        assert_eq!(
            parse(&"x".repeat(2_001)).expect_err("bytes")[0].code,
            "query_too_long"
        );
        assert_eq!(
            parse("").expect_err("empty query")[0].code,
            "expected_field"
        );
    }

    #[test]
    fn registry_is_versioned_and_complete() {
        let registry = registry();
        assert_eq!(registry.version, "mql/1");
        assert_eq!(registry.fields.len(), FIELDS.len());
        for spec in FIELDS {
            assert_eq!(Field::from_name(spec.name).expect("field").spec(), spec);
            assert_eq!(
                Field::from_name(spec.name).expect("field").kind(),
                spec.kind
            );
        }
        // The registry is stable and every name is unique.
        let mut names: Vec<&str> = FIELDS.iter().map(|field| field.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), FIELDS.len());
    }
}
