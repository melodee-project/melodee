//! Static HTML extraction for Curation sources (ADR-0107).
//!
//! The parser never executes scripts, loads subresources or treats page
//! numbering as a rank unless the page explicitly declares ranked semantics.

use scraper::{ElementRef, Html, Selector};

use crate::curations::import::{
    CreditOrder, DraftRow, ImportError, ParsedEnvelope, parse_credit_line,
};

/// Extraction hints for a declarative source template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HtmlOptions {
    /// Declared credit order.
    pub credit_order: CreditOrder,
    /// Declared ordering (`ranked`, `chronological`, `alphabetical`, `unranked`,
    /// or `custom`), when a source template requires it.
    pub ordering: Option<&'static str>,
}

impl Default for HtmlOptions {
    fn default() -> Self {
        Self {
            credit_order: CreditOrder::ArtistFirst,
            ordering: None,
        }
    }
}

/// Extracted document facts.
#[derive(Debug, Clone, PartialEq)]
pub struct HtmlDocument {
    /// Candidate rows and row diagnostics.
    pub parsed: ParsedEnvelope,
    /// Page title or first heading, when present.
    pub title: Option<String>,
    /// Inferred ordering semantic.
    pub ordering_hint: Option<String>,
    /// Relative or absolute next-page link, when present.
    pub next_page: Option<String>,
    /// Explicit source count such as "Top 100", when declared.
    pub expected_size: Option<i32>,
    /// Detected tier labels.
    pub tiers: Vec<String>,
}

fn normalized_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn text_of(element: ElementRef<'_>) -> String {
    normalized_text(&element.text().collect::<Vec<_>>().join(" "))
}

fn selector(value: &str) -> Result<Selector, ImportError> {
    Selector::parse(value).map_err(|_| ImportError::Unsupported("invalid extraction selector".to_owned()))
}

fn document_title(document: &Html) -> Option<String> {
    let title = selector("title").ok()?;
    let heading = selector("h1").ok()?;
    document
        .select(&heading)
        .next()
        .map(text_of)
        .or_else(|| document.select(&title).next().map(text_of))
        .filter(|value| !value.is_empty())
}

fn context_text(document: &Html) -> String {
    let Ok(selector) = selector("title, h1, h2, p, p + p") else {
        return String::new();
    };
    document
        .select(&selector)
        .take(20)
        .map(text_of)
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn infer_ordering(document: &Html, declared: Option<&'static str>) -> String {
    if let Some(declared) = declared {
        return declared.to_owned();
    }
    let context = context_text(document);
    if context.contains("chronological") || context.contains("sequence only") {
        "chronological".to_owned()
    } else if context.contains("ranked") || context.contains("ranking") {
        "ranked".to_owned()
    } else {
        "unranked".to_owned()
    }
}

fn tier_badge(element: ElementRef<'_>) -> Option<String> {
    let selector = selector("strong, em").ok()?;
    for badge in element.select(&selector) {
        let text = text_of(badge);
        let lower = text.to_lowercase();
        let is_tier = (lower.starts_with("top ") && lower[4..].chars().all(|c| c.is_ascii_digit()))
            || lower.contains("tier")
            || lower.contains("honorable")
            || lower.contains("honourable")
            || lower.contains("runner");
        if is_tier && text.chars().count() <= 150 {
            return Some(text);
        }
    }
    None
}

fn list_items(document: &Html) -> Vec<ElementRef<'_>> {
    for query in ["main ol > li", "article ol > li", "ol > li"] {
        let Ok(selector) = selector(query) else {
            continue;
        };
        let items = document.select(&selector).collect::<Vec<_>>();
        if !items.is_empty() {
            return items;
        }
    }
    Vec::new()
}

fn list_start(document: &Html) -> i32 {
    selector("ol")
        .ok()
        .and_then(|selector| document.select(&selector).next())
        .and_then(|element| element.value().attr("start"))
        .and_then(|value| value.trim().parse::<i32>().ok())
        .filter(|value| *value >= 1)
        .unwrap_or(1)
}

fn explicit_count(context: &str) -> Option<i32> {
    let tokens: Vec<&str> = context.split_whitespace().collect();
    for window in tokens.windows(2) {
        if window[0].eq_ignore_ascii_case("top")
            && let Ok(value) = window[1]
                .trim_matches(|character: char| !character.is_ascii_digit())
                .parse::<i32>()
            && (1..=1_000_000).contains(&value)
        {
            return Some(value);
        }
    }
    None
}

fn next_page(document: &Html) -> Option<String> {
    let selector = selector("a[rel=next], a[rel~=next]").ok()?;
    document
        .select(&selector)
        .next()
        .and_then(|anchor| anchor.value().attr("href"))
        .map(str::trim)
        .filter(|href| !href.is_empty())
        .map(str::to_owned)
}

/// Extract ordered-list rows from static HTML. The caller supplies a source
/// template's credit order and optional ordering declaration.
///
/// # Errors
/// Returns [`ImportError`] for empty input, invalid UTF-8 or a page with no
/// applicable list/table extraction.
#[allow(clippy::too_many_lines)]
pub fn parse_html(bytes: &[u8], options: HtmlOptions) -> Result<HtmlDocument, ImportError> {
    if bytes.is_empty() {
        return Err(ImportError::Empty);
    }
    if bytes.len() > crate::curations::import::MAX_DOCUMENT_BYTES {
        return Err(ImportError::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| ImportError::InvalidUtf8)?;
    let document = Html::parse_document(text);
    let title = document_title(&document);
    let ordering = infer_ordering(&document, options.ordering);
    let context = context_text(&document);
    let expected_size = explicit_count(&context);
    let next_page = next_page(&document);
    let start = list_start(&document);
    let items = list_items(&document);
    if items.is_empty() {
        return Err(ImportError::Unsupported(
            "the document contains no supported ordered list".to_owned(),
        ));
    }
    let mut diagnostics = Vec::new();
    let mut rows = Vec::with_capacity(items.len());
    let mut tiers = Vec::new();
    for (index, item) in items.into_iter().enumerate() {
        let full_text = text_of(item);
        if full_text.is_empty() {
            continue;
        }
        let tier = tier_badge(item);
        if let Some(tier) = &tier
            && !tiers.contains(tier)
        {
            tiers.push(tier.clone());
        }
        let position = start.saturating_add(i32::try_from(index).unwrap_or(i32::MAX - 1));
        let line = position;
        let credit_text = tier.as_ref().map_or_else(
            || full_text.clone(),
            |badge| full_text.replace(badge, "").trim().to_owned(),
        );
        let mut row: DraftRow = parse_credit_line(
            &credit_text,
            position,
            line,
            options.credit_order,
            &mut diagnostics,
        );
        row.raw_excerpt = full_text;
        row.tier = tier;
        if ordering == "ranked" {
            let value = item
                .value()
                .attr("value")
                .and_then(|value| value.trim().parse::<i32>().ok());
            row.source_rank = value.or(Some(position));
        } else {
            row.source_rank = None;
        }
        rows.push(row);
    }
    if rows.is_empty() {
        return Err(ImportError::Unsupported(
            "the document list contained no entries".to_owned(),
        ));
    }
    Ok(HtmlDocument {
        parsed: ParsedEnvelope {
            metadata: None,
            rows,
            diagnostics,
        },
        title,
        ordering_hint: Some(ordering),
        next_page,
        expected_size,
        tiers,
    })
}

/// Explain why a page could not supply a deterministic extraction for an
/// operator. This is intentionally short and never includes page content.
#[must_use]
pub fn unsupported_reason(bytes: &[u8]) -> &'static str {
    if bytes.windows(6).any(|window| window.eq_ignore_ascii_case(b"<script")) {
        "the page requires active content; use clipboard or file fallback"
    } else {
        "no supported static Curation structure was found"
    }
}


impl HtmlDocument {
    /// Candidate rows, with the internal parsed envelope kept private.
    #[must_use]
    pub fn rows(&self) -> &[DraftRow] {
        &self.parsed.rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranked_fixture_extracts_shared_rank_and_ignores_sidebar_noise() {
        let html = include_str!("../../../design/curations/examples/ranked.html");
        let document = parse_html(
            html.as_bytes(),
            HtmlOptions {
                credit_order: CreditOrder::TitleFirst,
                ordering: None,
            },
        )
        .expect("parse ranked html");
        assert_eq!(document.rows().len(), 3);
        assert_eq!(document.parsed.rows[0].source_rank, Some(1));
        assert_eq!(document.parsed.rows[1].source_rank, Some(2));
        assert_eq!(document.parsed.rows[2].source_rank, Some(2));
        assert_eq!(document.parsed.rows[0].printed_artist, "North Window");
        assert_eq!(document.parsed.rows[0].printed_release, "Paper Satellites");
        assert_eq!(document.parsed.rows[0].printed_year, Some(1980));
        assert!(!document.parsed.rows.iter().any(|row| row.printed_artist == "Other Artist"));
        assert_eq!(document.ordering_hint.as_deref(), Some("ranked"));
    }

    #[test]
    fn chronological_fixture_preserves_sequence_and_tier_without_inventing_ranks() {
        let html = include_str!("../../../design/curations/examples/chronological.html");
        let document = parse_html(
            html.as_bytes(),
            HtmlOptions {
                credit_order: CreditOrder::ArtistFirst,
                ordering: None,
            },
        )
        .expect("parse chronological html");
        assert_eq!(document.rows().len(), 2);
        assert_eq!(document.parsed.rows[0].source_position, Some(323));
        assert_eq!(document.parsed.rows[1].source_position, Some(324));
        assert!(document.parsed.rows.iter().all(|row| row.source_rank.is_none()));
        assert_eq!(document.parsed.rows[0].tier.as_deref(), Some("Top 1000"));
        assert_eq!(document.parsed.rows[0].printed_artist, "The Beatles");
        assert_eq!(document.parsed.rows[0].printed_release, "The White Album");
        assert_eq!(document.ordering_hint.as_deref(), Some("chronological"));
    }

    #[test]
    fn ambiguous_numbering_without_a_ranked_context_does_not_become_a_rank() {
        let html = "<html><body><main><ol><li>North Window — Paper Satellites (1980)</li></ol></main></body></html>";
        let document = parse_html(html.as_bytes(), HtmlOptions::default()).expect("parse generic");
        assert_eq!(document.parsed.rows[0].source_rank, None);
        assert_eq!(document.ordering_hint.as_deref(), Some("unranked"));
    }
}

