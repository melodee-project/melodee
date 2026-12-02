//! C2A acceptance coverage: local draft formats and historical MQL inspection.
mod common;

use common::*;
use serde_json::json;

fn write(dir: &tempfile::TempDir, name: &str, body: &str) -> std::path::PathBuf {
    let path = dir.path().join(name);
    std::fs::write(&path, body).unwrap();
    path
}

#[test]
fn static_playlist_preserves_quotes_unicode_and_repeats() {
    let out = run(&[
        "-o",
        "json",
        "playlist",
        "validate",
        "docs/examples/playlist.json",
    ]);
    let report = json_stdout(&out);
    assert_eq!(report["summary"]["entry_count"], 3);
    assert_eq!(report["summary"]["order_and_repeats_preserved"], true);
    assert_eq!(report["summary"]["resolved_count"], serde_json::Value::Null);
    assert_eq!(report["server_mutated"], false);
    assert_eq!(report["api_contract"], false);
}

#[test]
fn invalid_draft_shapes_are_rejected_without_echo() {
    let dir = tempfile::tempdir().unwrap();
    for (name, body, expected) in [
        (
            "bad-version.json",
            r#"{"schema_version":2,"kind":"static","name":"x","entries":[]}"#,
            4,
        ),
        (
            "bad-kind.json",
            r#"{"schema_version":1,"kind":"dynamic","name":"x","entries":[]}"#,
            4,
        ),
        (
            "bad-entry.json",
            r#"{"schema_version":1,"kind":"static","name":"x","entries":[{"artist":"A","title":"T","unknown":"SECRET-DRAFT"}]}"#,
            4,
        ),
        (
            "bad-limit.json",
            r#"{"schema_version":1,"kind":"dynamic","name":"x","grammar_version":"v","mql":"starred:true","limit":0}"#,
            4,
        ),
        (
            "empty-mql.json",
            r#"{"schema_version":1,"kind":"dynamic","name":"x","grammar_version":"v","mql":"  "}"#,
            4,
        ),
    ] {
        let path = write(&dir, name, body);
        let out = run(&["-o", "json", "playlist", "validate", path.to_str().unwrap()]);
        assert_eq!(
            out.status.code(),
            Some(expected),
            "{name}: {}",
            stderr(&out)
        );
        assert!(!stderr(&out).contains("SECRET-DRAFT"));
    }
}

#[test]
fn concert_dates_entries_and_cover_intent_are_checked() {
    for (name, body, expected) in [
        (
            "leap.json",
            r#"{"schema_version":1,"name":"Set","event_date":"2024-02-29","entries":[{"artist":"A","title":"T"}]}"#,
            0,
        ),
        (
            "bad-date.json",
            r#"{"schema_version":1,"name":"Set","event_date":"2026-02-29","entries":[{"artist":"A","title":"T"}]}"#,
            4,
        ),
        (
            "empty.json",
            r#"{"schema_version":1,"name":"Set","entries":[]}"#,
            4,
        ),
        (
            "bad-variant.json",
            r#"{"schema_version":1,"name":"Set","entries":[{"artist":"A","title":"T","variant":"cover"}]}"#,
            4,
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = write(&dir, name, body);
        let out = run(&["-o", "json", "concert", "validate", path.to_str().unwrap()]);
        assert_eq!(
            out.status.code(),
            Some(expected),
            "{name}: {}",
            stderr(&out)
        );
    }
    let out = run(&[
        "-o",
        "json",
        "concert",
        "validate",
        "docs/examples/concert.json",
    ]);
    let report = json_stdout(&out);
    assert_eq!(report["summary"]["entry_count"], 5);
    assert_eq!(report["summary"]["cover_context_count"], 1);
    assert_eq!(report["summary"]["live_intent_count"], 1);
    assert_eq!(report["summary"]["studio_intent_count"], 4);
    assert_eq!(report["cover_substitution"], "never_automatic");
}

#[test]
fn oversized_local_draft_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("large.json");
    let mut body = Vec::with_capacity(8 * 1024 * 1024 + 32);
    body.extend_from_slice(
        b"{\"schema_version\":1,\"kind\":\"static\",\"name\":\"x\",\"entries\":[],\"pad\":\"",
    );
    body.resize(8 * 1024 * 1024 + 1, b'x');
    body.extend_from_slice(b"\"}");
    std::fs::write(&path, body).unwrap();
    let out = run(&["-o", "json", "playlist", "validate", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(4));
}

#[test]
fn missing_input_is_an_io_error() {
    let out = run(&[
        "-o",
        "json",
        "playlist",
        "validate",
        "/nonexistent/file.json",
    ]);
    assert_eq!(out.status.code(), Some(5));
}

#[test]
fn legacy_mql_wrapper_and_raw_text_are_inspected_not_executed() {
    let out = run(&[
        "-o",
        "json",
        "mql",
        "inspect",
        "docs/examples/legacy-mql.json",
    ]);
    let report = json_stdout(&out);
    assert_eq!(report["format"], "legacy_mql_wrapper_v2");
    assert_eq!(report["grammar_validated"], false);
    assert_eq!(report["query_executed"], false);
    assert_eq!(report["target_user_present"], false);

    let dir = tempfile::tempdir().unwrap();
    let raw = write(&dir, "query.mql", "starred:true");
    let out = run(&["-o", "json", "mql", "inspect", raw.to_str().unwrap()]);
    let report = json_stdout(&out);
    assert_eq!(report["format"], "raw_mql_text");
    assert_eq!(report["grammar_validated"], false);

    let bad = write(
        &dir,
        "bad.json",
        r#"{"schemaVersion":1,"id":"x","isEnabled":true,"name":"n","comment":null,"isPublic":false,"forUserId":null,"entityType":"songs","mqlQuery":"starred:true","orderBy":"random","songLimit":1}"#,
    );
    let out = run(&["-o", "json", "mql", "inspect", bad.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(4));
}

#[test]
fn fixture_counts_match_checked_in_examples() {
    let out = run(&[
        "-o",
        "json",
        "playlist",
        "validate",
        "docs/examples/playlist.json",
    ]);
    let value = json_stdout(&out);
    assert_eq!(value["summary"]["entry_count"], 3);
    let out = run(&[
        "-o",
        "json",
        "legacy",
        "inspect",
        "docs/examples/legacy-state.ndjson",
    ]);
    let value = json_stdout(&out);
    assert_eq!(value["row_count"], 2);
    let _ = json!({});
}
