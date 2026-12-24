//! Static HTML extraction for Curation sources (ADR-0107).
//!
//! The parser never executes scripts, loads subresources or treats page
//! numbering as a rank unless the page explicitly declares ranked semantics.

use tl::{NodeHandle, Parser, ParserOptions, VDom};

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

impl HtmlDocument {
    /// Candidate rows.
    #[must_use]
    pub fn rows(&self) -> &[DraftRow] {
        &self.parsed.rows
    }
}

fn normalized_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn text_of(handle: NodeHandle, parser: &Parser<'_>) -> String {
    handle
        .get(parser)
        .map_or_default(|node| normalized_text(&node.inner_text(parser)))
}

fn attr(handle: NodeHandle, parser: &Parser<'_>, key: &str) -> Option<String> {
    let node = handle.get(parser)?;
    let tag = node.as_tag()?;
    tag.attributes()
        .get(key)?
        .map(|value| value.as_utf8_str().into_owned())
}

fn query_all(dom: &VDom<'_>, selector: &str) -> Vec<NodeHandle> {
    dom.query_selector(selector)
        .map_or_default(Iterator::collect)
}

fn document_title(dom: &VDom<'_>, parser: &Parser<'_>) -> Option<String> {
    for selector in ["h1", "title"] {
        if let Some(handle) = query_all(dom, selector).into_iter().next() {
            let text = text_of(handle, parser);
            if !text.is_empty() {
                return Some(text);
            }
        }
    }
    None
}

fn context_text(dom: &VDom<'_>, parser: &Parser<'_>) -> String {
    let mut text = String::new();
    for selector in ["title", "h1", "h2", "p"] {
        for handle in query_all(dom, selector).into_iter().take(20) {
            text.push_str(&text_of(handle, parser));
            text.push(' ');
        }
    }
    text.to_ascii_lowercase()
}

fn infer_ordering(dom: &VDom<'_>, parser: &Parser<'_>, declared: Option<&'static str>) -> String {
    if let Some(declared) = declared {
        return declared.to_owned();
    }
    let context = context_text(dom, parser);
    if context.contains("chronological") || context.contains("sequence only") {
        "chronological".to_owned()
    } else if context.contains("ranked") || context.contains("ranking") {
        "ranked".to_owned()
    } else {
        "unranked".to_owned()
    }
}

fn tier_pattern(lower: &str) -> Option<(usize, usize)> {
    for prefix in ["top ", "tier "] {
        if let Some(start) = lower.find(prefix) {
            let mut end = start + prefix.len();
            while end < lower.len() && lower.as_bytes()[end].is_ascii_alphanumeric() {
                end += 1;
            }
            if end > start + prefix.len() {
                return Some((start, end));
            }
        }
    }
    for phrase in ["honorable mention", "honourable mention", "runner-up"] {
        if let Some(start) = lower.find(phrase) {
            return Some((start, start + phrase.len()));
        }
    }
    None
}

fn extract_tier(text: &str) -> Option<(String, String)> {
    let lower = text.to_ascii_lowercase();
    let (start, end) = tier_pattern(&lower)?;
    let tier = text.get(start..end)?.trim().to_owned();
    if tier.is_empty() || tier.chars().count() > 150 {
        return None;
    }
    let credit = format!("{} {}", &text[..start], &text[end..]);
    Some((tier, normalized_text(&credit)))
}

fn collect_descendants(
    handle: NodeHandle,
    parser: &Parser<'_>,
    tag_name: &str,
    out: &mut Vec<NodeHandle>,
) {
    let Some(node) = handle.get(parser) else {
        return;
    };
    let Some(tag) = node.as_tag() else {
        return;
    };
    if tag.name().as_utf8_str() == tag_name {
        out.push(handle);
    }
    let children = tag.children();
    let children = children.top();
    for index in 0..children.len() {
        if let Some(child) = children.get(index) {
            collect_descendants(*child, parser, tag_name, out);
        }
    }
}

fn list_items(dom: &VDom<'_>, parser: &Parser<'_>) -> Vec<NodeHandle> {
    let mut items = Vec::new();
    for selector in ["main", "article"] {
        for scope in query_all(dom, selector) {
            collect_descendants(scope, parser, "li", &mut items);
        }
        if !items.is_empty() {
            return items;
        }
    }
    query_all(dom, "li")
}

fn list_start(dom: &VDom<'_>, parser: &Parser<'_>) -> i32 {
    query_all(dom, "ol")
        .into_iter()
        .find_map(|handle| attr(handle, parser, "start"))
        .and_then(|value| value.trim().parse::<i32>().ok())
        .filter(|value| *value >= 1)
        .unwrap_or(1)
}

fn explicit_count(context: &str) -> Option<i32> {
    let (start, end) = tier_pattern(context)?;
    context
        .get(start..end)?
        .trim()
        .strip_prefix("top ")?
        .parse::<i32>()
        .ok()
        .filter(|value| (1..=1_000_000).contains(value))
}

fn next_page(dom: &VDom<'_>, parser: &Parser<'_>) -> Option<String> {
    for handle in query_all(dom, "a") {
        let Some(rel) = attr(handle, parser, "rel") else {
            continue;
        };
        if rel
            .split_whitespace()
            .any(|value| value.eq_ignore_ascii_case("next"))
        {
            return attr(handle, parser, "href")
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty());
        }
    }
    None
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
    let dom = tl::parse(text, ParserOptions::default())
        .map_err(|_| ImportError::Unsupported("the document could not be parsed".to_owned()))?;
    let parser = dom.parser();
    let title = document_title(&dom, parser);
    let ordering = infer_ordering(&dom, parser, options.ordering);
    let context = context_text(&dom, parser);
    let expected_size = explicit_count(&context);
    let next_page = next_page(&dom, parser);
    let start = list_start(&dom, parser);
    let items = list_items(&dom, parser);
    if items.is_empty() {
        return Err(ImportError::Unsupported(
            "the document contains no supported ordered list".to_owned(),
        ));
    }
    let mut diagnostics = Vec::new();
    let mut rows = Vec::with_capacity(items.len());
    let mut tiers = Vec::new();
    for (index, item) in items.into_iter().enumerate() {
        let full_text = text_of(item, parser);
        if full_text.is_empty() {
            continue;
        }
        let extracted = extract_tier(&full_text);
        let tier = extracted.as_ref().map(|(tier, _)| tier.clone());
        if let Some(tier) = &tier
            && !tiers.contains(tier)
        {
            tiers.push(tier.clone());
        }
        let position = start.saturating_add(i32::try_from(index).unwrap_or(i32::MAX - 1));
        let line = position;
        let credit_text = extracted
            .as_ref()
            .map_or_else(|| full_text.clone(), |(_, credit)| credit.clone());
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
            let value =
                attr(item, parser, "value").and_then(|value| value.trim().parse::<i32>().ok());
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
    if bytes
        .windows(6)
        .any(|window| window.eq_ignore_ascii_case(b"<script"))
    {
        "the page requires active content; use clipboard or file fallback"
    } else {
        "no supported static Curation structure was found"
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
        assert!(
            !document
                .parsed
                .rows
                .iter()
                .any(|row| row.printed_artist == "Other Artist")
        );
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
        assert!(
            document
                .parsed
                .rows
                .iter()
                .all(|row| row.source_rank.is_none())
        );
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
