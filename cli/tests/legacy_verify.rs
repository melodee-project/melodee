//! C2B acceptance coverage: schema-1 manifest, schema and evidence verification.
mod common;

use common::*;
use serde_json::{Value, json};
use std::path::Path;

fn verify(path: &Path) -> std::process::Output {
    run(&["-o", "json", "legacy", "verify", path.to_str().unwrap()])
}

fn report(out: &std::process::Output) -> Value {
    serde_json::from_slice(&out.stdout).expect("verification report")
}

fn problem_codes(value: &Value) -> Vec<String> {
    value["problems"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item["code"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn with_manifest(builder: &ExportBuilder, mutate: impl FnOnce(&mut Value)) -> Vec<u8> {
    let mut manifest = builder.manifest();
    mutate(&mut manifest);
    serde_json::to_vec(&manifest).unwrap()
}

#[test]
fn authoritative_shape_verifies_and_emits_only_aggregates() {
    let dir = tempfile::tempdir().unwrap();
    let builder = ExportBuilder::new();
    let path = builder.build(dir.path());
    let out = verify(&path);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let value = report(&out);
    assert_eq!(value["verified"], true);
    assert_eq!(value["archive_layout"], "single_root");
    assert_eq!(value["checksums_verified"], true);
    assert_eq!(value["row_counts_verified"], true);
    assert_eq!(value["schema_verified"], true);
    assert_eq!(value["evidence_verified"], true);
    assert_eq!(value["credentials_imported"], false);
    assert_eq!(value["roles_imported"], false);
    assert_eq!(value["manifest_unsigned"], true);
    assert_eq!(
        value["preparation"]["status"],
        "ready_for_authorized_mapping"
    );
    assert_eq!(value["members"]["track-plays.ndjson"]["rows"], 2);
    assert_eq!(value["evidence"]["play_rows"], 2);
    assert_eq!(value["evidence"]["repeated_identity_candidates"], 0);
    assert_eq!(value["evidence"]["tracks_without_provider_id"], 2);

    let text = stdout(&out) + &stderr(&out);
    for secret in [
        "SECRET-CREDENTIAL-SENTINEL",
        "one@example.test",
        "This is \"SPECIAL\"",
        "夜の道",
        "00000000-0000-4000-8000-000000000103",
    ] {
        assert!(!text.contains(secret), "verification leaked {secret}");
    }
}

#[test]
fn verification_is_deterministic_and_accepts_a_flat_layout() {
    let dir = tempfile::tempdir().unwrap();
    let mut builder = ExportBuilder::new();
    builder.root = None;
    let path = builder.build(dir.path());
    let first = verify(&path);
    let second = verify(&path);
    assert_eq!(first.status.code(), Some(0));
    assert_eq!(second.status.code(), Some(0));
    assert_eq!(first.stdout, second.stdout);
    assert_eq!(report(&first)["archive_layout"], "flat");
}

#[test]
fn checksum_and_count_mismatches_fail() {
    let dir = tempfile::tempdir().unwrap();
    let builder = ExportBuilder::new();

    let checksum = with_manifest(&builder, |manifest| {
        manifest["checksums"]["users.ndjson"] = json!("0".repeat(64));
    });
    let path = builder.build_with_manifest(dir.path(), &checksum);
    let out = verify(&path);
    assert_eq!(out.status.code(), Some(4));
    let value = report(&out);
    assert_eq!(value["checksums_verified"], false);
    assert!(problem_codes(&value).contains(&"checksum_mismatch".to_owned()));

    let count = with_manifest(&builder, |manifest| {
        manifest["counts"]["users.ndjson"] = json!(99);
    });
    let path = builder.build_with_manifest(dir.path(), &count);
    let out = verify(&path);
    assert_eq!(out.status.code(), Some(4));
    let value = report(&out);
    assert_eq!(value["row_counts_verified"], false);
    assert!(problem_codes(&value).contains(&"count_mismatch".to_owned()));
}

#[test]
fn schema_unknown_fields_and_oversized_content_fail_closed() {
    let dir = tempfile::tempdir().unwrap();
    let mut builder = ExportBuilder::new();
    builder.append(
        "users.ndjson",
        json!({"publicId":"00000000-0000-4000-8000-000000000099","token":"SECRET-SCHEMA"}),
    );
    let path = builder.build(dir.path());
    let out = verify(&path);
    assert_eq!(out.status.code(), Some(4));
    let value = report(&out);
    assert_eq!(value["schema_verified"], false);
    assert!(!stdout(&out).contains("SECRET-SCHEMA"));
    assert!(!stderr(&out).contains("SECRET-SCHEMA"));
}

#[test]
fn contradictory_and_missing_identity_evidence_fails() {
    let dir = tempfile::tempdir().unwrap();

    let mut duplicate = ExportBuilder::new();
    duplicate.append(
        "catalog-evidence.ndjson",
        json!({
            "kind":"track",
            "publicId":"00000000-0000-4000-8000-000000000103",
            "artist":"Different Artist",
            "artistMbid":null,
            "title":"Different Title",
            "release":"Example release",
            "releaseDate":"2026-10-01",
            "releaseMbid":null,
            "trackMbid":null,
            "trackNumber":9,
            "durationMs":1,
            "fileSize":1,
            "legacyFileHash":"different"
        }),
    );
    let path = duplicate.build(dir.path());
    let out = verify(&path);
    assert_eq!(out.status.code(), Some(4));
    let value = report(&out);
    assert_eq!(value["schema_verified"], true);
    assert_eq!(value["evidence_verified"], false);
    assert_eq!(value["evidence"]["duplicate_evidence_public_ids"], 1);
    assert_eq!(value["evidence"]["contradictory_identity_evidence"], 1);

    let mut missing = ExportBuilder::new();
    missing.set(
        "entity-states.ndjson",
        &[json!({
            "createdAt":"2026-01-01T00:00:00.000000Z",
            "updatedAt":"2026-01-02T00:00:00.000000Z",
            "entity":"track",
            "entityPublicId":"00000000-0000-4000-8000-000000000999",
            "userPublicId":"00000000-0000-4000-8000-000000000001",
            "starred":true,"hated":false,"pinned":false,"rating":1,"playCount":0,"lastPlayedAt":null
        })],
    );
    let path = missing.build(dir.path());
    let out = verify(&path);
    assert_eq!(out.status.code(), Some(4));
    let value = report(&out);
    assert_eq!(value["schema_verified"], true);
    assert_eq!(value["evidence"]["state_rows_without_evidence"], 1);
    assert!(problem_codes(&value).contains(&"state_missing_evidence".to_owned()));
}

#[test]
fn wrong_kind_and_unknown_users_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let mut wrong_kind = ExportBuilder::new();
    wrong_kind.set(
        "entity-states.ndjson",
        &[json!({
            "createdAt":"2026-01-01T00:00:00.000000Z",
            "updatedAt":"2026-01-02T00:00:00.000000Z",
            "entity":"release",
            "entityPublicId":"00000000-0000-4000-8000-000000000103",
            "userPublicId":"00000000-0000-4000-8000-000000000001",
            "starred":false,"hated":false,"pinned":false,"rating":0,"playCount":0,"lastPlayedAt":null
        })],
    );
    let path = wrong_kind.build(dir.path());
    let out = verify(&path);
    assert_eq!(out.status.code(), Some(4));
    let value = report(&out);
    assert_eq!(value["schema_verified"], true);
    assert_eq!(value["evidence"]["state_rows_with_wrong_entity_kind"], 1);

    let mut unknown = ExportBuilder::new();
    unknown.set(
        "track-plays.ndjson",
        &[json!({
            "playedAt":"2026-11-24T21:00:00.000000Z",
            "trackPublicId":"00000000-0000-4000-8000-000000000103",
            "userPublicId":"00000000-0000-4000-8000-000000000998",
            "durationSeconds":10,
            "completed":true
        })],
    );
    let path = unknown.build(dir.path());
    let out = verify(&path);
    assert_eq!(out.status.code(), Some(4));
    let value = report(&out);
    assert_eq!(value["schema_verified"], true);
    assert_eq!(value["evidence"]["play_rows_with_unknown_user"], 1);
}

#[test]
fn unsupported_non_empty_members_and_missing_members_fail() {
    let dir = tempfile::tempdir().unwrap();
    let mut unsupported = ExportBuilder::new();
    unsupported.set("playlists.ndjson", &[json!({})]);
    let path = unsupported.build(dir.path());
    let out = verify(&path);
    assert_eq!(out.status.code(), Some(4));
    let value = report(&out);
    assert_eq!(value["schema_verified"], false);
    assert!(
        value["unsupported_members"]
            .as_array()
            .unwrap()
            .iter()
            .any(|member| member == "playlists.ndjson")
    );

    let builder = ExportBuilder::new();
    let path = builder.build_without(dir.path(), "track-plays.ndjson");
    let out = verify(&path);
    assert_eq!(out.status.code(), Some(4));
    let value = report(&out);
    assert!(
        problem_codes(&value).contains(&"member_missing".to_owned()),
        "{value}"
    );
    assert!(
        value["unsupported_members"].as_array().unwrap().is_empty(),
        "a missing member is not an unsupported schema"
    );
}

#[test]
fn unknown_and_duplicate_archive_members_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let builder = ExportBuilder::new();
    let manifest = serde_json::to_vec(&builder.manifest()).unwrap();
    let mut files: Vec<(&str, &[u8])> = builder
        .members
        .iter()
        .map(|(name, body)| (*name, body.as_slice()))
        .collect();
    files.push(("manifest.json", manifest.as_slice()));
    files.push(("unexpected.txt", b"x"));
    let path = dir.path().join("extra.zip");
    write_zip(&path, Some("legacy-user-state"), &files);
    assert_eq!(verify(&path).status.code(), Some(4));

    let duplicate_path = dir.path().join("duplicate.zip");
    write_raw_zip(
        &duplicate_path,
        &[
            ("manifest.json", manifest.as_slice()),
            ("users.ndjson", b"{}\n"),
            ("users.ndjson", b"{}\n"),
        ],
    );
    assert_eq!(verify(&duplicate_path).status.code(), Some(4));
}

#[test]
fn manifest_contract_violations_fail_without_a_report() {
    let dir = tempfile::tempdir().unwrap();
    let builder = ExportBuilder::new();
    for (tag, mutate) in [
        (
            "generated-at",
            Box::new(|manifest: &mut Value| manifest["generatedAt"] = json!("not-a-timestamp"))
                as Box<dyn Fn(&mut Value)>,
        ),
        (
            "schema-version",
            Box::new(|manifest: &mut Value| manifest["schemaVersion"] = json!(2))
                as Box<dyn Fn(&mut Value)>,
        ),
        (
            "unknown-field",
            Box::new(|manifest: &mut Value| manifest["extra"] = json!(true))
                as Box<dyn Fn(&mut Value)>,
        ),
        (
            "missing-checksums",
            Box::new(|manifest: &mut Value| {
                manifest["checksums"]
                    .as_object_mut()
                    .unwrap()
                    .remove("users.ndjson");
            }) as Box<dyn Fn(&mut Value)>,
        ),
    ] {
        let manifest = with_manifest(&builder, mutate);
        let path = builder.build_with_manifest(dir.path(), &manifest);
        let out = verify(&path);
        assert_eq!(out.status.code(), Some(4), "{tag}");
        assert!(out.stdout.is_empty(), "{tag} must not emit a report");
    }
}

#[test]
fn non_zip_input_is_rejected() {
    let out = run(&[
        "-o",
        "json",
        "legacy",
        "verify",
        "docs/examples/legacy-state.ndjson",
    ]);
    assert_eq!(out.status.code(), Some(4));
    assert!(out.stdout.is_empty());
}

#[test]
fn report_has_no_personal_or_credential_values() {
    let dir = tempfile::tempdir().unwrap();
    let builder = ExportBuilder::new();
    let path = builder.build(dir.path());
    let out = verify(&path);
    assert_eq!(out.status.code(), Some(0));
    let value = report(&out);
    let serialized = serde_json::to_string(&value).unwrap();
    for secret in [
        "listener-one",
        "listener-two",
        "SECRET-CREDENTIAL-SENTINEL",
        "one@example.test",
        "two@example.test",
        "synthetic-hash",
        "Example Ensemble",
    ] {
        assert!(!serialized.contains(secret), "report leaked {secret}");
    }
}
