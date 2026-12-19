//! Boundary behavior is explicit and does not depend on allocation grace.

use melodee_metadata::{
    EngineError, InputRole, MAX_SIDECAR_BYTES, ParseContext, Registry, parse_bytes,
};

#[test]
fn byte_limit_is_exact_and_over_limit_is_not_parsed() {
    let registry = Registry::production();
    let at_limit = vec![b'a'; MAX_SIDECAR_BYTES];
    let parsed = parse_bytes(
        &registry,
        "notes.txt",
        &at_limit,
        InputRole::Ordinary,
        &ParseContext::default(),
        None,
    )
    .expect("at the limit");
    assert!(!parsed.reason_codes().contains(&"LIMIT_EXCEEDED"));
    let mut over = at_limit;
    over.push(b'a');
    let error = parse_bytes(
        &registry,
        "notes.txt",
        &over,
        InputRole::Ordinary,
        &ParseContext::default(),
        None,
    )
    .expect_err("over the limit");
    assert!(matches!(error, EngineError::LimitExceeded { .. }));
}

#[test]
fn overlong_cue_line_is_reported_and_not_parsed_as_a_field() {
    let registry = Registry::production();
    let mut input = String::from(
        "PERFORMER \"Artist\"\nTITLE \"Album\"\nFILE \"a.flac\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"One\"\n    INDEX 01 00:00:00\n",
    );
    input.push_str("REM NOTE ");
    input.push_str(&"x".repeat(4_100));
    input.push('\n');
    let parsed = parse_bytes(
        &registry,
        "album.cue",
        input.as_bytes(),
        InputRole::Ordinary,
        &ParseContext::default(),
        None,
    )
    .expect("bounded parse");
    assert!(parsed.reason_codes().contains(&"LINE_TOO_LONG"));
    assert!(parsed.claims.iter().any(|claim| {
        matches!(
            claim.key,
            melodee_metadata::FieldKey::Release(melodee_metadata::FieldKind::ReleaseTitle)
        )
    }));
}
