//! Fast C6 admin/reporting command tests against a controlled loopback server.
mod common;

use common::*;
use serde_json::Value;

const TOKEN: &str = "0123456789abcdef0123456789abcdef";
const JOB: &str = "11111111-1111-4111-8111-111111111111";
const ASSET: &str = "22222222-2222-4222-8222-222222222222";

fn env() -> Vec<(&'static str, &'static str)> {
    vec![("MELODEE_AUTOMATION_TOKEN", TOKEN)]
}

fn capabilities(max_artwork_bytes: u64) -> Response {
    Response::json(&format!(
        r#"{{"apiVersion":"v1","serverVersion":"0.0.0","authentication":["bearer"],"maxPageSize":100,"maxArtworkBytes":{max_artwork_bytes},"rangeStreaming":true,"streamValidator":"sha256","playPolicyRevision":1,"playMinimumPlayedMs":30000,"playMinimumFractionBasisPoints":5000}}"#
    ))
}

fn capabilities_without_artwork_limit() -> Response {
    Response::json(
        r#"{"apiVersion":"v1","serverVersion":"0.0.0","authentication":["bearer"],"maxPageSize":100,"rangeStreaming":true,"streamValidator":"sha256","playPolicyRevision":1,"playMinimumPlayedMs":30000,"playMinimumFractionBasisPoints":5000}"#,
    )
}

fn request_text(requests: &[Vec<u8>], index: usize) -> String {
    String::from_utf8_lossy(&requests[index]).into_owned()
}

#[test]
fn coverage_is_offline_complete_and_every_admin_operation_has_a_command() {
    let out = run(&["-o", "json", "admin", "coverage"]);
    let value = json_stdout(&out);
    let provenance: Value = serde_json::from_str(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/contracts/openapi/PROVENANCE.json"
        ))
        .expect("vendored provenance"),
    )
    .expect("valid provenance json");
    assert_eq!(value["contract"], provenance["contractVersion"]);
    assert_eq!(
        value["operation_count"],
        provenance["surface"]["operations"]
    );
    assert_eq!(
        value["admin_operation_count"],
        provenance["surface"]["administrativeOperations"]
    );
    let rows = value["rows"].as_array().unwrap();
    assert_eq!(
        rows.len() as u64,
        provenance["surface"]["administrativeOperations"]
            .as_u64()
            .unwrap()
    );
    for row in rows {
        let command = row["cli_command"].as_str().unwrap();
        assert!(
            !command.starts_with("admin api"),
            "unmapped operation {}",
            row["operation_id"]
        );
        let path = row["path"].as_str().unwrap_or_default();
        let method = row["method"].as_str().unwrap_or_default();
        let curation_policy = path.starts_with("/api/v1/admin/curations")
            || path.starts_with("/api/v1/admin/curation-")
            || path.starts_with("/api/v1/admin/reports/curation")
            || path.starts_with("/api/v1/admin/reports/acclaim")
            || (path.starts_with("/api/v1/admin/releases/") && path.ends_with("/curations"))
            || (path.starts_with("/api/v1/admin/artists/") && path.ends_with("/curations"));
        let interactive_only = path.starts_with("/api/v1/admin/accounts")
            || path.starts_with("/api/v1/admin/storage/")
            || path == "/api/v1/admin/auth/mail-diagnostics"
            || (path.starts_with("/api/v1/admin/reports/") && method != "GET" && !curation_policy)
            || path == "/api/v1/admin/reviews/bulk-delete"
            || path.starts_with("/api/v1/admin/ingest/sidecar-inspector");
        if interactive_only {
            assert!(
                row["required_scope"].is_null(),
                "interactive-only admin operation must not advertise a scope: {}",
                row["operation_id"]
            );
        } else {
            assert!(
                row["required_scope"].is_string(),
                "scoped admin operation must declare its automation scope: {}",
                row["operation_id"]
            );
        }
    }
}

#[test]
fn coverage_scopes_match_the_api_authorization_table() {
    let out = run(&["-o", "json", "admin", "coverage"]);
    let value = json_stdout(&out);
    let rows = value["rows"].as_array().unwrap();
    let scope = |id: &str| {
        rows.iter()
            .find(|row| row["operation_id"] == id)
            .unwrap_or_else(|| panic!("missing operation {id}"))["required_scope"]
            .as_str()
            .map(str::to_owned)
    };
    // Provider administration uses its dedicated scope pair, not operations.*.
    assert_eq!(
        scope("adminListProviderCircuits").as_deref(),
        Some("providers.read")
    );
    assert_eq!(
        scope("adminResetProviderCircuit").as_deref(),
        Some("providers.write")
    );
    // The bounded job collection is reachable with operations.read.
    assert_eq!(scope("adminListJobs").as_deref(), Some("operations.read"));
    // Delivery-notification administration is scoped operations.read/write by
    // the current API authorization table.
    assert_eq!(
        scope("adminListNotifications").as_deref(),
        Some("operations.read")
    );
    assert_eq!(
        scope("adminTestNotification").as_deref(),
        Some("operations.write")
    );

    // The local capability report must not tell operators that listener-owned
    // state needs an interactive session when the API accepts listener scopes.
    let capabilities = run(&["-o", "json", "capabilities"]);
    let value = json_stdout(&capabilities);
    let listener = value["listener_automation_scopes"].as_array().unwrap();
    assert_eq!(
        listener
            .iter()
            .filter_map(|scope| scope.as_str())
            .collect::<Vec<_>>(),
        ["listener.read", "listener.write"]
    );
    let sessions = value["interactive_session_required"].as_array().unwrap();
    for required in ["automation_credentials", "compatibility_credentials"] {
        assert!(sessions.iter().any(|entry| entry == required), "{value}");
    }
    for listener_owned in [
        "playlists",
        "mql",
        "notifications",
        "public_sharing",
        "history",
    ] {
        assert!(
            !sessions.iter().any(|entry| entry == listener_owned),
            "{listener_owned} is no longer session-only: {value}"
        );
    }
}

#[test]
fn reports_request_the_published_path_and_format() {
    let mock = serve_one(Response::json(
        r#"{"artists":2,"systemArtists":0,"releases":1,"tracks":10,"memberships":10,"playableTracks":10,"unknownDurationTracks":0,"totalDurationMs":1000,"dictionaryVersion":1,"generatedAt":"2026-11-29T00:00:00Z"}"#,
    ));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "reports",
            "catalog",
            "--timezone",
            "UTC",
        ],
        &env(),
        &[],
    );
    let value = json_stdout(&out);
    assert_eq!(value["tracks"], 10);
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with("GET /api/v1/admin/reports/catalog?"));
    assert!(request.contains("format=json"));
    assert!(request.contains("timezone=UTC"));
    assert!(request.contains(&format!("authorization: Bearer {TOKEN}")));
}

#[test]
fn csv_reports_are_streamed_verbatim_to_stdout_or_a_file() {
    let mock = serve_one(
        Response::json("metric,value\nartists,2\ntracks,10\n")
            .without_content_type()
            .header("Content-Type", "text/csv; charset=utf-8"),
    );
    let out = run_with_env(
        &[
            "--server", &mock.url, "-o", "csv", "admin", "reports", "catalog",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stdout(&out), "metric,value\nartists,2\ntracks,10\n");
    assert!(!stdout(&out).starts_with('{'));
    assert!(request_text(&mock.requests(), 0).contains("format=csv"));

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("catalog.csv");
    let mock = serve_one(
        Response::json("metric,value\nartists,2\n")
            .without_content_type()
            .header("Content-Type", "text/csv; charset=utf-8"),
    );
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "csv",
            "admin",
            "reports",
            "catalog",
            "--out",
            file.to_str().unwrap(),
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout(&out).is_empty());
    assert_eq!(
        std::fs::read_to_string(file).unwrap(),
        "metric,value\nartists,2\n"
    );
}

#[test]
fn report_json_can_be_written_to_a_file_without_stdout_contamination() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("report.json");
    let mock = serve_one(Response::json(r#"{"artists":1,"tracks":2}"#));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "reports",
            "catalog",
            "--out",
            file.to_str().unwrap(),
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout(&out).is_empty());
    let value: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!(value["tracks"], 2);
}

#[test]
fn job_events_parse_sse_once_without_json_contamination() {
    let mock = serve_one(
        Response::json(
            "event: progress\ndata: {\"id\":\"11111111-1111-4111-8111-111111111111\",\"kind\":\"report\",\"state\":\"running\",\"cancelRequested\":false,\"stage\":\"catalog\",\"percent\":50}\n\n",
        )
        .without_content_type()
        .header("Content-Type", "text/event-stream"),
    );
    let out = run_with_env(
        &[
            "--server", &mock.url, "-o", "json", "admin", "jobs", "events", JOB,
        ],
        &env(),
        &[],
    );
    let value: Value = serde_json::from_slice(&out.stdout).expect("one JSON event");
    assert_eq!(value["state"], "running");
    assert_eq!(value["percent"], 50);
    let request = request_text(&mock.requests(), 0);
    assert!(request.contains(&format!("GET /api/v1/admin/jobs/{JOB}/events?once=true")));
    assert!(request.contains("accept: text/event-stream"));
}

#[test]
fn destructive_operations_require_yes_before_any_request() {
    let out = run_with_env(
        &[
            "--server",
            "http://127.0.0.1:1",
            "-o",
            "json",
            "admin",
            "storage",
            "quarantine",
            ASSET,
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(4));
    assert!(stderr(&out).contains("CONFIRMATION_REQUIRED"));
}

#[test]
fn forbidden_admin_errors_distinguish_missing_scope() {
    let mock = serve_one(
        Response::json(
            r#"{"error":{"code":"forbidden","message":"scope reporting.read is required"}}"#,
        )
        .status("403 Forbidden"),
    );
    let out = run_with_env(
        &[
            "--server", &mock.url, "-o", "json", "admin", "reports", "catalog",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(6));
    let error: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(error["code"], "SCOPE_REQUIRED");
    assert_eq!(error["server_code"], "forbidden");
}

#[test]
fn generic_admin_api_uses_the_generated_operation_metadata() {
    let mock = serve_one(Response::json(r#"{"revision":2}"#));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "api",
            "adminCancelJob",
            "--param",
            &format!("job_id={JOB}"),
            "--data",
            r#"{"reason":"operator request"}"#,
            "--yes",
        ],
        &env(),
        &[],
    );
    let value = json_stdout(&out);
    assert_eq!(value["revision"], 2);
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with(&format!("POST /api/v1/admin/jobs/{JOB}/cancel")));
    assert!(request.contains(r#""reason":"operator request""#));
}

#[test]
fn storage_and_job_controls_serialize_typed_requests() {
    let mock = serve_one(Response::json(
        r#"[{"id":"22222222-2222-4222-8222-222222222222","name":"main","kind":"local","mountPath":"/srv/media","status":"online","ownerEpoch":3,"priority":10,"minFreeBytes":0}]"#,
    ));
    let out = run_with_env(
        &[
            "--server", &mock.url, "-o", "json", "admin", "storage", "volumes",
        ],
        &env(),
        &[],
    );
    let value = json_stdout(&out);
    assert_eq!(value[0]["status"], "online");

    let mock = serve_one(Response::json(r#"{"revision":4}"#));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "jobs",
            "control",
            "report",
            "--disable",
            "--pause",
            "--max-running",
            "1",
            "--timeout-ms",
            "1000",
            "--max-attempts",
            "2",
            "--expected-revision",
            "3",
        ],
        &env(),
        &[],
    );
    let value = json_stdout(&out);
    assert_eq!(value["revision"], 4);
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with("PUT /api/v1/admin/job-controls/report"));
    assert!(request.contains(r#""enabled":false"#));
    assert!(request.contains(r#""paused":true"#));
}

#[test]
fn inbound_review_diagnostics_use_published_paths_and_bounds() {
    let mock = serve_one(Response::json(
        r#"{"volume":"77777777-7777-4777-8777-777777777777","path":"depot/release-a","kind":"directory","openReviewCount":0,"directOpenReviewCount":0,"reasonCounts":[],"entries":[],"reviews":[],"reviewsTruncated":false,"ingestState":null,"latestScan":null}"#,
    ));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "storage",
            "inbound-reviews",
            "--volume",
            "77777777-7777-4777-8777-777777777777",
            "--path",
            "depot/release-a",
            "--limit",
            "50",
            "--review-limit",
            "25",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(json_stdout(&out)["openReviewCount"], 0);
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with("GET /api/v1/admin/storage/inbound/reviews?"));
    assert!(request.contains("volume=77777777-7777-4777-8777-777777777777"));
    assert!(request.contains("path=depot%2Frelease-a"));
    assert!(request.contains("limit=50"));
    assert!(request.contains("reviewLimit=25"));

    let invalid = run_with_env(
        &[
            "--server",
            "http://127.0.0.1:1",
            "-o",
            "json",
            "admin",
            "storage",
            "inbound-reviews",
            "--volume",
            "77777777-7777-4777-8777-777777777777",
            "--review-limit",
            "201",
        ],
        &env(),
        &[],
    );
    assert_eq!(invalid.status.code(), Some(4));
    assert!(stderr(&invalid).contains("INVALID_INPUT"));
}

#[test]
fn ingest_and_normalize_enqueue_use_published_bodies() {
    let mock = serve_one(Response::json(
        r#"{"jobId":"11111111-1111-4111-8111-111111111111","state":"queued"}"#,
    ));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "jobs",
            "enqueue-ingest",
            "22222222-2222-4222-8222-222222222222",
            "--source-path",
            "inbound/release-a",
            "--generation",
            "2",
            "--current-year",
            "2026",
            "--main-artist-kind",
            "group",
            "--credit-kind",
            "person",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(json_stdout(&out)["state"], "queued");
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with("POST /api/v1/admin/jobs/ingest"));
    assert!(request.contains(r#""sourcePath":"inbound/release-a""#));
    assert!(request.contains(r#""generation":2"#));
    assert!(request.contains(r#""currentYear":2026"#));
    assert!(request.contains(r#""creditKind":"person""#));

    let mock = serve_one(Response::json(
        r#"{"jobId":"11111111-1111-4111-8111-111111111111","state":"queued"}"#,
    ));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "jobs",
            "enqueue-normalize",
            "22222222-2222-4222-8222-222222222222",
            "--source-path",
            "inbound/staged.wav",
            "--output-path",
            "inbound/normalized.mp3",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(json_stdout(&out)["state"], "queued");
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with("POST /api/v1/admin/jobs/normalize"));
    assert!(request.contains(r#""sourcePath":"inbound/staged.wav""#));
    assert!(request.contains(r#""outputPath":"inbound/normalized.mp3""#));
}

#[test]
fn enqueue_paths_are_validated_before_any_request() {
    let out = run_with_env(
        &[
            "--server",
            "http://127.0.0.1:1",
            "-o",
            "json",
            "admin",
            "jobs",
            "enqueue-normalize",
            "22222222-2222-4222-8222-222222222222",
            "--source-path",
            "../escape.wav",
            "--output-path",
            "inbound/normalized.mp3",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(4));
    assert!(stderr(&out).contains("INVALID_INPUT"));

    let out = run_with_env(
        &[
            "--server",
            "http://127.0.0.1:1",
            "-o",
            "json",
            "admin",
            "jobs",
            "enqueue-normalize",
            "22222222-2222-4222-8222-222222222222",
            "--source-path",
            "inbound/staged.wav",
            "--output-path",
            "inbound/staged.wav",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(4));
    assert!(stderr(&out).contains("INVALID_INPUT"));
}

#[test]
fn artwork_variant_is_streamed_to_a_private_file_with_etag_and_no_auth() {
    let artwork = "33333333-3333-4333-8333-333333333333";
    let bytes = b"\xff\xd8\xff\xe0synthetic-jpeg-variant";
    let mock = serve_one(
        Response::json("")
            .without_content_type()
            .header("Content-Type", "image/jpeg")
            .header("ETag", "\"sha256:abc\"")
            .header("Cache-Control", "public, max-age=31536000, immutable")
            .body(bytes),
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("art.jpg");
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "artwork",
            "show",
            artwork,
            "--revision",
            "2",
            "--size",
            "250",
            "--out",
            file.to_str().unwrap(),
        ],
        &[],
        &["MELODEE_AUTOMATION_TOKEN"],
    );
    let value = json_stdout(&out);
    assert_eq!(value["id"], artwork);
    assert_eq!(value["revision"], 2);
    assert_eq!(value["size"], 250);
    assert_eq!(value["bytes"], bytes.len());
    assert_eq!(value["etag"], "\"sha256:abc\"");
    assert_eq!(value["not_modified"], false);
    assert_eq!(std::fs::read(&file).unwrap(), bytes);
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with(&format!("GET /api/v1/artworks/{artwork}/2/250")));
    assert!(!request.to_ascii_lowercase().contains("authorization:"));
}

#[test]
fn artwork_variant_conditional_request_reports_not_modified_without_writing() {
    let artwork = "33333333-3333-4333-8333-333333333333";
    let mock = serve_one(
        Response::json("")
            .status("304 Not Modified")
            .without_content_type()
            .header("ETag", "\"sha256:abc\"")
            .body(b""),
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("art.jpg");
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "artwork",
            "show",
            artwork,
            "--revision",
            "1",
            "--size",
            "100",
            "--out",
            file.to_str().unwrap(),
            "--if-none-match",
            "\"sha256:abc\"",
        ],
        &[],
        &["MELODEE_AUTOMATION_TOKEN"],
    );
    let value = json_stdout(&out);
    assert_eq!(value["not_modified"], true);
    assert_eq!(value["etag"], "\"sha256:abc\"");
    assert!(value["path"].is_null());
    assert!(!file.exists());
    let request = request_text(&mock.requests(), 0);
    assert!(
        request
            .to_ascii_lowercase()
            .contains("if-none-match: \"sha256:abc\"")
    );
}

#[test]
fn artwork_variant_and_upload_reject_invalid_input_before_a_request() {
    let unreachable = "http://127.0.0.1:1";
    for args in [
        vec![
            "--server",
            unreachable,
            "-o",
            "json",
            "artwork",
            "show",
            "not-a-uuid",
            "--revision",
            "1",
            "--size",
            "100",
            "--out",
            "/tmp/unused.jpg",
        ],
        vec![
            "--server",
            unreachable,
            "-o",
            "json",
            "artwork",
            "show",
            "33333333-3333-4333-8333-333333333333",
            "--revision",
            "0",
            "--size",
            "100",
            "--out",
            "/tmp/unused.jpg",
        ],
        vec![
            "--server",
            unreachable,
            "-o",
            "json",
            "artwork",
            "show",
            "33333333-3333-4333-8333-333333333333",
            "--revision",
            "1",
            "--size",
            "123",
            "--out",
            "/tmp/unused.jpg",
        ],
    ] {
        let out = run_with_env(&args, &[], &["MELODEE_AUTOMATION_TOKEN"]);
        assert_eq!(out.status.code(), Some(4), "{args:?}");
        assert!(stderr(&out).contains("INVALID_INPUT"));
    }

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("art.png");
    std::fs::write(&file, b"\x89PNG\r\n\x1a\nnonempty").unwrap();
    let out = run_with_env(
        &[
            "--server",
            unreachable,
            "-o",
            "json",
            "admin",
            "artwork",
            "upload",
            "artist",
            "33333333-3333-4333-8333-333333333333",
            "--file",
            file.to_str().unwrap(),
            "--content-type",
            "image/gif",
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(4));
    assert!(stderr(&out).contains("INVALID_INPUT"));
}

#[test]
fn artwork_upload_sends_raw_bytes_and_rejects_oversize_files_locally() {
    let artwork = "44444444-4444-4444-8444-444444444444";
    let artist = "33333333-3333-4333-8333-333333333333";
    let bytes = b"\x89PNG\r\n\x1a\nraw-artwork-body";
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("art.png");
    std::fs::write(&file, bytes).unwrap();
    let mock = serve(vec![
        capabilities(52_428_800),
        Response::json(&format!(
            r#"{{"id":"{artwork}","revision":1,"width":64,"height":64,"sizes":[100,250,500],"basePath":"/api/v1/artworks/{artwork}/1"}}"#
        ))
        .status("201 Created"),
    ]);
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "artwork",
            "upload",
            "artist",
            artist,
            "--file",
            file.to_str().unwrap(),
            "--content-type",
            "image/png",
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(json_stdout(&out)["id"], artwork);
    let request = mock.requests().pop().unwrap();
    let text = String::from_utf8_lossy(&request);
    assert!(
        text.to_ascii_lowercase()
            .contains("content-type: image/png")
    );
    assert!(
        request.windows(bytes.len()).any(|window| window == bytes),
        "raw artwork bytes must be the request body"
    );

    // A .webp file is sent with its matching content type without an override.
    let webp_bytes = b"RIFF\x1a\x00\x00\x00WEBPraw-artwork-body";
    let webp = dir.path().join("cover.webp");
    std::fs::write(&webp, webp_bytes).unwrap();
    let webp_mock = serve(vec![
        capabilities_without_artwork_limit(),
        Response::json(&format!(
            r#"{{"id":"{artwork}","revision":2,"width":64,"height":64,"sizes":[100,250,500],"basePath":"/api/v1/artworks/{artwork}/2"}}"#
        ))
        .status("201 Created"),
    ]);
    let out = run_with_env(
        &[
            "--server",
            &webp_mock.url,
            "-o",
            "json",
            "admin",
            "artwork",
            "upload",
            "artist",
            artist,
            "--file",
            webp.to_str().unwrap(),
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(json_stdout(&out)["revision"], 2);
    let request = webp_mock.requests().pop().unwrap();
    let text = String::from_utf8_lossy(&request);
    assert!(
        text.to_ascii_lowercase()
            .contains("content-type: image/webp")
    );
    assert!(
        request
            .windows(webp_bytes.len())
            .any(|window| window == webp_bytes),
        "raw WebP artwork bytes must be the request body"
    );

    let big = dir.path().join("big.png");
    let file = std::fs::File::create(&big).unwrap();
    file.set_len(10 * 1024 * 1024 + 1).unwrap();
    let big_mock = serve(vec![capabilities(10 * 1024 * 1024)]);
    let out = run_with_env(
        &[
            "--server",
            &big_mock.url,
            "-o",
            "json",
            "admin",
            "artwork",
            "upload",
            "artist",
            artist,
            "--file",
            big.to_str().unwrap(),
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(4));
    assert!(stderr(&out).contains("INVALID_INPUT"));
    assert_eq!(
        big_mock.requests().len(),
        1,
        "the oversize file must be rejected before the upload request"
    );
}

#[test]
fn report_range_and_timezone_errors_preserve_server_status_and_code() {
    let mock = serve_one(Response::json(
        r#"{"error":{"code":"invalid_range","message":"fromMillis must not be after toMillis"}}"#,
    ).status("400 Bad Request"));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "reports",
            "ingestion",
            "--from-millis",
            "2000",
            "--to-millis",
            "1000",
            "--timezone",
            "UTC",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(6));
    let error: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(error["code"], "REQUEST_REJECTED");
    assert_eq!(error["server_code"], "invalid_range");
    assert_eq!(error["http_status"], 400);

    let mock = serve_one(
        Response::json(r#"{"error":{"code":"invalid_input","message":"unknown timezone"}}"#)
            .status("422 Unprocessable Entity"),
    );
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "reports",
            "ingestion",
            "--timezone",
            "Not/AZone",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(6));
    let error: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(error["code"], "REQUEST_REJECTED");
    assert_eq!(error["server_code"], "invalid_input");
    assert_eq!(error["http_status"], 422);
}

#[test]
fn artwork_variant_rejects_wrong_media_type_and_server_errors() {
    let artwork = "33333333-3333-4333-8333-333333333333";
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("art.bin");
    let mock = serve_one(
        Response::json("not an image")
            .without_content_type()
            .header("Content-Type", "text/plain"),
    );
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "artwork",
            "show",
            artwork,
            "--revision",
            "1",
            "--size",
            "100",
            "--out",
            file.to_str().unwrap(),
        ],
        &[],
        &["MELODEE_AUTOMATION_TOKEN"],
    );
    assert_eq!(out.status.code(), Some(7));
    assert!(stderr(&out).contains("CONTRACT_ERROR"));
    assert!(!file.exists());

    let mock = serve_one(
        Response::json(r#"{"error":{"code":"not_found","message":"artwork not found"}}"#)
            .status("404 Not Found"),
    );
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "artwork",
            "show",
            artwork,
            "--revision",
            "1",
            "--size",
            "100",
            "--out",
            file.to_str().unwrap(),
        ],
        &[],
        &["MELODEE_AUTOMATION_TOKEN"],
    );
    assert_eq!(out.status.code(), Some(6));
    let error: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(error["code"], "NOT_FOUND");
    assert_eq!(error["http_status"], 404);

    let png = dir.path().join("art.png");
    std::fs::write(&png, b"\x89PNG\r\n\x1a\nsmall").unwrap();
    let mock = serve(vec![
        capabilities(52_428_800),
        Response::json("")
            .status("413 Payload Too Large")
            .without_content_type(),
    ]);
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "artwork",
            "upload",
            "artist",
            artwork,
            "--file",
            png.to_str().unwrap(),
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(6));
    let error: Value =
        serde_json::from_str(stderr(&out).lines().last().expect("error line")).unwrap();
    assert_eq!(error["http_status"], 413);
}

const ARTIST: &str = "33333333-3333-4333-8333-333333333333";
const RELEASE: &str = "44444444-4444-4444-8444-444444444444";
const TRACK: &str = "55555555-5555-4555-8555-555555555555";
const INVITATION: &str = "66666666-6666-4666-8666-666666666666";

fn admin_ok() -> Response {
    Response::json(r#"{"revision":2}"#)
}

#[test]
fn new_admin_edit_commands_send_published_bodies() {
    // Confirmation is required before any request for a sensitive edit.
    let unconfirmed = run_with_env(
        &[
            "--server",
            "http://127.0.0.1:1",
            "-o",
            "json",
            "admin",
            "catalog",
            "artist",
            "update",
            ARTIST,
            "--revision",
            "1",
            "--display-name",
            "Renamed",
        ],
        &env(),
        &[],
    );
    assert_eq!(unconfirmed.status.code(), Some(4));
    assert!(stderr(&unconfirmed).contains("CONFIRMATION_REQUIRED"));

    let mock = serve_one(admin_ok());
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "catalog",
            "artist",
            "update",
            ARTIST,
            "--revision",
            "1",
            "--display-name",
            "Renamed",
            "--sort-name",
            "Renamed, The",
            "--kind",
            "group",
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(json_stdout(&out)["revision"], 2);
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with(&format!("PUT /api/v1/admin/artists/{ARTIST} HTTP/1.1")));
    assert!(request.contains(r#""revision":1"#));
    assert!(request.contains(r#""displayName":"Renamed""#));
    assert!(request.contains(r#""sortName":"Renamed, The""#));
    assert!(request.contains(r#""kind":"group""#));

    let mock = serve_one(admin_ok());
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "catalog",
            "release",
            "update",
            RELEASE,
            "--revision",
            "3",
            "--title",
            "New Title",
            "--original-year",
            "1999",
            "--main-artist-id",
            ARTIST,
            "--classification",
            "live",
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(json_stdout(&out)["revision"], 2);
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with(&format!("PUT /api/v1/admin/releases/{RELEASE} HTTP/1.1")));
    assert!(request.contains(r#""originalYear":1999"#));
    assert!(request.contains(&format!(r#""mainArtistId":"{ARTIST}""#)));
    assert!(request.contains(r#""classification":"live""#));

    let mock = serve_one(admin_ok());
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "catalog",
            "track",
            "update",
            TRACK,
            "--revision",
            "4",
            "--title",
            "New Track Title",
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(json_stdout(&out)["revision"], 2);
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with(&format!("PUT /api/v1/admin/tracks/{TRACK} HTTP/1.1")));
    assert!(request.contains(r#""title":"New Track Title""#));

    let dir = tempfile::tempdir().unwrap();
    let credits = dir.path().join("credits.json");
    std::fs::write(
        &credits,
        r#"[{"artistId":"33333333-3333-4333-8333-333333333333","role":"composer","position":1,"billingText":"A. Person"}]"#,
    )
    .unwrap();
    let mock = serve_one(admin_ok());
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "catalog",
            "track",
            "credits",
            TRACK,
            "--revision",
            "5",
            "--credits-file",
            credits.to_str().unwrap(),
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(json_stdout(&out)["revision"], 2);
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with(&format!(
        "PUT /api/v1/admin/tracks/{TRACK}/credits HTTP/1.1"
    )));
    assert!(request.contains(r#""role":"composer""#));
}

#[test]
fn new_admin_read_commands_use_published_paths_and_queries() {
    let mock = serve_one(Response::json(
        r#"{"artistKinds":["person"],"releaseClassifications":["studio"],"creditRoles":["composer"]}"#,
    ));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "catalog",
            "vocabulary",
        ],
        &env(),
        &[],
    );
    assert_eq!(json_stdout(&out)["creditRoles"][0], "composer");
    assert!(
        request_text(&mock.requests(), 0)
            .starts_with("GET /api/v1/admin/editing/vocabulary HTTP/1.1")
    );

    let mock = serve_one(Response::json(r#"{"items":[],"nextCursor":null}"#));
    let out = run_with_env(
        &[
            "--server", &mock.url, "-o", "json", "admin", "catalog", "merges", "--limit", "7",
            "--cursor", ARTIST,
        ],
        &env(),
        &[],
    );
    assert_eq!(json_stdout(&out)["items"].as_array().unwrap().len(), 0);
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with("GET /api/v1/admin/merges?"));
    assert!(request.contains("limit=7"));
    assert!(request.contains(&format!("cursor={ARTIST}")));

    let mock = serve_one(Response::json(
        r#"{"id":"77777777-7777-4777-8777-777777777777","referencesByKind":[],"droppedCreditRows":[],"droppedAssetLock":false,"droppedFieldLocks":[]}"#,
    ));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "catalog",
            "merge-show",
            "77777777-7777-4777-8777-777777777777",
        ],
        &env(),
        &[],
    );
    assert_eq!(
        json_stdout(&out)["id"],
        "77777777-7777-4777-8777-777777777777"
    );
    assert!(
        request_text(&mock.requests(), 0)
            .starts_with("GET /api/v1/admin/merges/77777777-7777-4777-8777-777777777777 HTTP/1.1")
    );

    let mock = serve_one(Response::json(r#"{"items":[],"nextCursor":null}"#));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "artwork",
            "owners",
            "--owner-kind",
            "release",
            "--owner-id",
            RELEASE,
            "--limit",
            "5",
        ],
        &env(),
        &[],
    );
    assert_eq!(json_stdout(&out)["items"].as_array().unwrap().len(), 0);
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with("GET /api/v1/admin/artworks?"));
    assert!(request.contains("ownerKind=release"));
    assert!(request.contains(&format!("ownerId={RELEASE}")));

    let mock = serve_one(Response::json(
        r#"{"id":"88888888-8888-4888-8888-888888888888","derivatives":[]}"#,
    ));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "artwork",
            "owner-show",
            "88888888-8888-4888-8888-888888888888",
        ],
        &env(),
        &[],
    );
    assert_eq!(
        json_stdout(&out)["id"],
        "88888888-8888-4888-8888-888888888888"
    );
    assert!(
        request_text(&mock.requests(), 0).starts_with(
            "GET /api/v1/admin/artworks/88888888-8888-4888-8888-888888888888 HTTP/1.1"
        )
    );

    let mock = serve_one(Response::json(
        r#"{"id":"99999999-9999-4999-8999-999999999999","trackId":"55555555-5555-4555-8555-555555555555","mediaFormat":"mp3","digestAlgorithm":"sha256","contentDigest":"abc","byteSize":1,"lifecycleState":"active","preferred":true,"quarantined":false,"locked":false,"available":true,"createdAtMs":1}"#,
    ));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "storage",
            "asset",
            "99999999-9999-4999-8999-999999999999",
        ],
        &env(),
        &[],
    );
    assert_eq!(
        json_stdout(&out)["id"],
        "99999999-9999-4999-8999-999999999999"
    );
    assert!(request_text(&mock.requests(), 0).starts_with(
        "GET /api/v1/admin/storage/assets/99999999-9999-4999-8999-999999999999 HTTP/1.1"
    ));
}

#[test]
fn account_invitation_commands_cover_the_lifecycle_without_leaking_the_token() {
    let mock = serve_one(Response::json(r#"{"items":[],"nextCursor":null}"#));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "accounts",
            "invitations",
        ],
        &env(),
        &[],
    );
    assert_eq!(json_stdout(&out)["items"].as_array().unwrap().len(), 0);
    assert!(
        request_text(&mock.requests(), 0)
            .starts_with("GET /api/v1/admin/accounts/invitations HTTP/1.1")
    );

    let enrollment = "a".repeat(64);
    let mock = serve_one(Response::json(&format!(
        r#"{{"id":"{INVITATION}","accountId":"{ARTIST}","displayName":"Invitee","accountStatus":"active","capabilities":["admin_reports"],"invitedBy":"{ARTIST}","createdAtMillis":1,"expiresAtMillis":2,"status":"pending","signInReady":false,"enrollmentToken":"{enrollment}","enrollmentPath":"/auth/invitations"}}"#
    )));
    let dir = tempfile::tempdir().unwrap();
    let out_path = dir.path().join("invitation.json");
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "accounts",
            "invite",
            "--display-name",
            "Invitee",
            "--capability",
            "admin_reports",
            "--expires-in-hours",
            "24",
            "--out",
            out_path.to_str().unwrap(),
            "--yes",
        ],
        &env(),
        &[],
    );
    let value = json_stdout(&out);
    assert_eq!(value["id"], INVITATION);
    assert_eq!(value["enrollment_token_file"], out_path.to_str().unwrap());
    assert!(!stdout(&out).contains(&enrollment));
    assert!(!stderr(&out).contains(&enrollment));
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with("POST /api/v1/admin/accounts/invitations HTTP/1.1"));
    assert!(request.contains(r#""displayName":"Invitee""#));
    assert!(request.contains(r#""capabilities":["admin_reports"]"#));
    assert!(request.contains(r#""expiresInHours":24"#));
    let stored = std::fs::read_to_string(&out_path).unwrap();
    assert!(
        stored.contains(&enrollment),
        "the token is in the private file"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&out_path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    let out = run_with_env(
        &[
            "--server",
            "http://127.0.0.1:1",
            "-o",
            "json",
            "admin",
            "accounts",
            "cancel-invitation",
            INVITATION,
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(4));
    assert!(stderr(&out).contains("CONFIRMATION_REQUIRED"));

    let mock = serve_one(Response::json("").status("204 No Content"));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "accounts",
            "cancel-invitation",
            INVITATION,
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(json_stdout(&out)["cancelled"], true);
    assert!(request_text(&mock.requests(), 0).starts_with(&format!(
        "DELETE /api/v1/admin/accounts/invitations/{INVITATION} HTTP/1.1"
    )));

    // Re-issuing targets the existing account and keeps the replacement token
    // out of stdout, stderr and the process arguments.
    let replacement = "b".repeat(64);
    let mock = serve_one(Response::json(&format!(
        r#"{{"id":"{INVITATION}","accountId":"{ARTIST}","displayName":"Invitee","accountStatus":"active","capabilities":["admin_reports"],"invitedBy":"{ARTIST}","createdAtMillis":1,"expiresAtMillis":2,"status":"pending","signInReady":false,"enrollmentToken":"{replacement}","enrollmentPath":"/auth/invitations"}}"#
    )));
    let out_path = dir.path().join("reissued.json");
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "accounts",
            "reinvite",
            ARTIST,
            "--expires-in-hours",
            "12",
            "--out",
            out_path.to_str().unwrap(),
            "--yes",
        ],
        &env(),
        &[],
    );
    let value = json_stdout(&out);
    assert_eq!(value["accountId"], ARTIST);
    assert_eq!(value["enrollment_token_file"], out_path.to_str().unwrap());
    assert!(!stdout(&out).contains(&replacement));
    assert!(!stderr(&out).contains(&replacement));
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with(&format!(
        "POST /api/v1/admin/accounts/{ARTIST}/invitations HTTP/1.1"
    )));
    assert!(request.contains(r#""expiresInHours":12"#));
    assert!(
        std::fs::read_to_string(&out_path)
            .unwrap()
            .contains(&replacement),
        "the replacement token is in the private file"
    );
}

#[test]
fn new_admin_edit_denials_keep_scope_and_capability_codes() {
    for (message, expected) in [
        ("scope catalog.admin.write is required", "SCOPE_REQUIRED"),
        (
            "capability admin_catalog is required",
            "CAPABILITY_REQUIRED",
        ),
    ] {
        let mock = serve_one(
            Response::json(&format!(
                r#"{{"error":{{"code":"forbidden","message":"{message}"}}}}"#
            ))
            .status("403 Forbidden"),
        );
        let out = run_with_env(
            &[
                "--server",
                &mock.url,
                "-o",
                "json",
                "admin",
                "catalog",
                "artist",
                "update",
                ARTIST,
                "--revision",
                "1",
                "--display-name",
                "Renamed",
                "--yes",
            ],
            &env(),
            &[],
        );
        assert_eq!(out.status.code(), Some(6));
        let text = stderr(&out);
        let line = text.lines().rfind(|line| !line.trim().is_empty()).unwrap();
        let error: Value = serde_json::from_str(line).unwrap();
        assert_eq!(error["code"], expected, "{error}");
    }
}

#[test]
fn drop_janitor_reuses_schedule_and_report_surfaces() {
    let volume = "22222222-2222-4222-8222-222222222222";
    let schedule = "33333333-3333-4333-8333-333333333333";
    let snap = "44444444-4444-4444-8444-444444444444";
    let mock = serve(vec![
        Response::json(&format!(
            r#"[{{"id":"{volume}","name":"Main","status":"active"}}]"#
        )),
        Response::json(&format!(
            r#"{{"id":"{schedule}","kind":"drop_janitor","hasPayload":true}}"#
        )),
        Response::json(r#"{"enqueued":1}"#),
        Response::json(&format!(
            r#"{{"items":[{{"id":"{JOB}","state":"queued"}}]}}"#
        )),
        Response::json(r#"{"state":"succeeded"}"#),
        Response::json(&format!(
            r#"[{{"id":"{snap}","kind":"drop_janitor","generatedAt":"2026-12-11T00:00:00Z","dictionaryVersion":1}}]"#
        )),
        Response::json(&format!(
            r#"{{"schemaVersion":1,"volume":"{volume}","jobId":"{JOB}","enforce":false,"counts":{{"reclaim":1}},"entries":[]}}"#
        )),
        Response::json(r#"{}"#),
    ]);
    let out = run_with_env(
        &["--server", &mock.url, "-o", "json", "admin", "drop-janitor"],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let value = json_stdout(&out);
    assert_eq!(value["jobId"], JOB);
    assert_eq!(value["enforce"], false);
    let requests = mock.requests();
    assert!(request_text(&requests, 0).starts_with("GET /api/v1/admin/storage/volumes"));
    let created = request_text(&requests, 1);
    assert!(created.starts_with("POST /api/v1/admin/job-schedules"));
    assert!(created.contains(r#""kind":"drop_janitor""#));
    assert!(created.contains("volumeName"));
    assert!(created.contains("Main"));
    assert!(created.contains(r#"\"enforce\":false"#));
    // Without --drop-directory the payload omits it so the API resolves the
    // volume's watcher drop instead of assuming `incoming`.
    assert!(!created.contains("dropDirectory"), "{created}");
    // The account payload must not pin the volume id, because the per-volume
    // seeding query would then believe a periodic janitor already exists.
    assert!(!created.contains(volume));
    assert!(request_text(&requests, 2).starts_with("POST /api/v1/admin/job-schedules/run-due"));
    assert!(request_text(&requests, 3).starts_with("GET /api/v1/admin/jobs?"));
    assert!(request_text(&requests, 3).contains("kind=drop_janitor"));
    assert!(request_text(&requests, 3).contains(&format!("schedule={schedule}")));
    assert!(request_text(&requests, 4).starts_with(&format!("GET /api/v1/admin/jobs/{JOB}")));
    assert!(request_text(&requests, 5).starts_with("GET /api/v1/admin/reports/snapshots?"));
    assert!(
        request_text(&requests, 6)
            .starts_with(&format!("GET /api/v1/admin/reports/snapshots/{snap}"))
    );
    assert!(
        request_text(&requests, 7)
            .starts_with(&format!("DELETE /api/v1/admin/job-schedules/{schedule}"))
    );
}

#[test]
fn drop_janitor_sends_an_explicit_drop_directory_when_requested() {
    let volume = "22222222-2222-4222-8222-222222222222";
    let schedule = "33333333-3333-4333-8333-333333333333";
    let snap = "44444444-4444-4444-8444-444444444444";
    let mock = serve(vec![
        Response::json(&format!(
            r#"[{{"id":"{volume}","name":"Main","status":"active"}}]"#
        )),
        Response::json(&format!(
            r#"{{"id":"{schedule}","kind":"drop_janitor","hasPayload":true}}"#
        )),
        Response::json(r#"{"enqueued":1}"#),
        Response::json(&format!(
            r#"{{"items":[{{"id":"{JOB}","state":"queued"}}]}}"#
        )),
        Response::json(r#"{"state":"succeeded"}"#),
        Response::json(&format!(
            r#"[{{"id":"{snap}","kind":"drop_janitor","generatedAt":"2026-12-11T00:00:00Z","dictionaryVersion":1}}]"#
        )),
        Response::json(&format!(
            r#"{{"schemaVersion":1,"volume":"{volume}","jobId":"{JOB}","enforce":false,"counts":{{}},"entries":[]}}"#
        )),
        Response::json(r#"{}"#),
    ]);
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "drop-janitor",
            "--drop-directory",
            "complete",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let created = request_text(&mock.requests(), 1);
    assert!(
        created.contains(r#"\"dropDirectory\":\"complete\""#),
        "{created}"
    );
}

#[test]
fn track_metadata_editor_commands_use_the_published_paths_and_fields() {
    let membership = "66666666-6666-4666-8666-666666666666";
    let mock = serve_one(Response::json(r#"{"revision":3,"releaseRevision":4}"#));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "catalog",
            "track",
            "update",
            TRACK,
            "--revision",
            "2",
            "--title",
            "Corrected Song",
            "--sort-title",
            "Song, Corrected",
            "--comment",
            "Editorial note",
            "--bpm",
            "128",
            "--membership-id",
            membership,
            "--position",
            "3",
            "--release-id",
            RELEASE,
            "--release-revision",
            "4",
            "--release-year",
            "1999",
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let value = json_stdout(&out);
    assert_eq!(value["revision"], 3);
    assert_eq!(value["releaseRevision"], 4);
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with("PUT /api/v1/admin/tracks/"));
    assert!(request.contains(r#""title":"Corrected Song""#));
    assert!(request.contains(r#""sortTitle":"Song, Corrected""#));
    assert!(request.contains(r#""comment":"Editorial note""#));
    assert!(request.contains(r#""bpm":128"#));
    assert!(request.contains(r#""membership":{"id":"66666666-6666-4666-8666-666666666666""#));
    assert!(request.contains(r#""position":3"#));
    assert!(request.contains(r#""release":{"id":"44444444-4444-4444-8444-444444444444""#));
    assert!(request.contains(r#""revision":4"#));
    assert!(request.contains(r#""originalYear":1999"#));
}

#[test]
fn track_tag_read_and_write_commands_use_the_published_paths() {
    let membership = "66666666-6666-4666-8666-666666666666";
    let mock = serve_one(Response::json(&format!(
        r#"{{"revision":3,"membershipId":"{membership}","tags":{{"title":"Corrected Song","year":1999}}}}"#
    )));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "catalog",
            "track",
            "tags",
            TRACK,
            "--membership-id",
            membership,
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let value = json_stdout(&out);
    assert_eq!(value["tags"]["year"], 1999);
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with("GET /api/v1/admin/tracks/"));
    assert!(request.contains(&format!("/tags?membershipId={membership}")));

    let mock = serve_one(Response::json(&format!(
        r#"{{"status":"written","revision":3,"previousAssetId":"{ASSET}","assetId":"{ASSET}","tags":{{"title":"Corrected Song"}}}}"#
    )));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "catalog",
            "track",
            "write-tags",
            TRACK,
            "--revision",
            "3",
            "--membership-id",
            membership,
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let value = json_stdout(&out);
    assert_eq!(value["status"], "written");
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with("POST /api/v1/admin/tracks/"));
    assert!(request.contains("/tags/write"));
    assert!(request.contains(r#""revision":3"#));
    assert!(request.contains(&format!(r#""membershipId":"{membership}""#)));
}

#[test]
fn artist_merge_commands_use_published_paths_and_bodies() {
    let dir = tempfile::tempdir().unwrap();
    let mappings = dir.path().join("mappings.json");
    std::fs::write(
        &mappings,
        format!(r#"[{{"sourceReleaseId":"{RELEASE}","targetReleaseId":null}}]"#),
    )
    .unwrap();
    let target = "77777777-7777-4777-8777-777777777777";

    // A merge without --yes sends no request.
    let unconfirmed = run_with_env(
        &[
            "--server",
            "http://127.0.0.1:1",
            "-o",
            "json",
            "admin",
            "catalog",
            "artist",
            "merge",
            ARTIST,
            "--target-artist-id",
            target,
            "--reason",
            "duplicate artist",
            "--mappings-file",
            mappings.to_str().unwrap(),
        ],
        &env(),
        &[],
    );
    assert_eq!(unconfirmed.status.code(), Some(4));
    assert!(stderr(&unconfirmed).contains("CONFIRMATION_REQUIRED"));

    // Preview is a read-only POST and needs no confirmation.
    let mock = serve_one(admin_ok());
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "catalog",
            "artist",
            "merge-preview",
            ARTIST,
            "--target-artist-id",
            target,
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with(&format!(
        "POST /api/v1/admin/artists/{ARTIST}/merge/preview HTTP/1.1"
    )));
    assert!(request.contains(&format!(r#""targetArtistId":"{target}""#)));

    // The confirmed merge posts the reviewed mapping list.
    let mock = serve_one(admin_ok());
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "catalog",
            "artist",
            "merge",
            ARTIST,
            "--target-artist-id",
            target,
            "--reason",
            "duplicate artist",
            "--mappings-file",
            mappings.to_str().unwrap(),
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with(&format!(
        "POST /api/v1/admin/artists/{ARTIST}/merge HTTP/1.1"
    )));
    assert!(request.contains(r#""reason":"duplicate artist""#));
    assert!(request.contains(&format!(r#""sourceReleaseId":"{RELEASE}""#)));
    assert!(request.contains(r#""targetReleaseId":null"#));

    // The merge journal is listed and shown through the published read paths.
    let mock = serve_one(Response::json(r#"{"items":[],"nextCursor":null}"#));
    let out = run_with_env(
        &[
            "--server", &mock.url, "-o", "json", "admin", "catalog", "artist", "merges", "--limit",
            "5",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with("GET /api/v1/admin/artist-merges?"));
    assert!(request.contains("limit=5"));

    let mock = serve_one(Response::json(
        r#"{"id":"88888888-8888-4888-8888-888888888888"}"#,
    ));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "catalog",
            "artist",
            "merge-show",
            "88888888-8888-4888-8888-888888888888",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(request_text(&mock.requests(), 0).starts_with(
        "GET /api/v1/admin/artist-merges/88888888-8888-4888-8888-888888888888 HTTP/1.1"
    ));
}

#[test]
fn release_alias_commands_use_published_paths_and_bodies() {
    let release = "44444444-4444-4444-8444-444444444444";
    let alias = "55555555-5555-4555-8555-555555555555";

    let mock = serve_one(Response::json(r#"{"items":[],"nextCursor":null}"#));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "catalog",
            "release",
            "alias-list",
            release,
            "--limit",
            "5",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(json_stdout(&out)["items"].as_array().unwrap().len(), 0);
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with(&format!("GET /api/v1/admin/releases/{release}/aliases?")));
    assert!(request.contains("limit=5"));

    let body = format!(r#"{{"id":"{alias}","name":"Alt","scope":"release"}}"#);
    let mock = serve_one(Response::json(&body));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "catalog",
            "release",
            "alias-add",
            release,
            "--name",
            "Alt",
            "--scope",
            "release",
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(json_stdout(&out)["name"], "Alt");
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with(&format!(
        "POST /api/v1/admin/releases/{release}/aliases HTTP/1.1"
    )));
    assert!(request.contains(r#""name":"Alt""#));
    assert!(request.contains(r#""scope":"release""#));

    let body = format!(r#"{{"id":"{alias}","name":"New","scope":"release"}}"#);
    let mock = serve_one(Response::json(&body));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "catalog",
            "release",
            "alias-update",
            release,
            alias,
            "--name",
            "New",
            "--scope",
            "release",
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(json_stdout(&out)["name"], "New");
    let request = request_text(&mock.requests(), 0);
    assert!(request.starts_with(&format!(
        "PATCH /api/v1/admin/releases/{release}/aliases/{alias} HTTP/1.1"
    )));
    assert!(request.contains(r#""name":"New""#));

    let mock = serve_one(Response::json("null"));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "catalog",
            "release",
            "alias-delete",
            release,
            alias,
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(json_stdout(&out)["deleted"], true);
    assert!(request_text(&mock.requests(), 0).starts_with(&format!(
        "DELETE /api/v1/admin/releases/{release}/aliases/{alias} HTTP/1.1"
    )));
}

#[test]
fn sidecar_inspector_commands_use_published_paths_and_multipart() {
    let manifest = r#"{"maxBytes":1048576,"maxTableRows":100,"maxDiagnostics":100,"formats":[]}"#;
    let mock = serve_one(Response::json(manifest));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "ingest",
            "sidecar-inspector",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(json_stdout(&out)["maxBytes"], 1_048_576);
    assert!(
        request_text(&mock.requests(), 0)
            .starts_with("GET /api/v1/admin/ingest/sidecar-inspector HTTP/1.1")
    );

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("album.cue");
    std::fs::write(&file, b"FILE \"album.wav\" WAVE\n  TRACK 01 AUDIO\n").unwrap();
    let report = r#"{"reportVersion":1,"file":{},"parser":{},"outcome":{},"metrics":[],"sections":[],"diagnostics":{},"notes":[]}"#;
    let mock = serve(vec![Response::json(manifest), Response::json(report)]);
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "ingest",
            "sidecar-inspect",
            file.to_str().unwrap(),
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(json_stdout(&out)["reportVersion"], 1);
    let requests = mock.requests();
    assert!(
        request_text(&requests, 0)
            .starts_with("GET /api/v1/admin/ingest/sidecar-inspector HTTP/1.1")
    );
    let upload = request_text(&requests, 1);
    assert!(upload.starts_with("POST /api/v1/admin/ingest/sidecar-inspector/parse HTTP/1.1"));
    assert!(
        upload.contains("Content-Disposition: form-data; name=\"file\"; filename=\"album.cue\"")
    );
    assert!(upload.contains("TRACK 01 AUDIO"));
}

#[test]
fn curation_artwork_and_one_step_import_apply_with_cover_work_over_api() {
    let dir = tempfile::tempdir().unwrap();
    let cover_webp = dir.path().join("cover.WEBP");
    std::fs::write(&cover_webp, b"RIFF....WEBP").unwrap();
    let csv_file = dir.path().join("prog.csv");
    std::fs::write(
        &csv_file,
        "Rank,Artist,Release,Year\n1,Dream Theater,Scenes from a Memory,1999\n",
    )
    .unwrap();
    let portable_json = dir.path().join("portable.json");
    std::fs::write(
        &portable_json,
        r#"{"formatVersion":1,"sourceKey":"prog-archives","sourceName":"Prog Archives","curationKey":"top-prog","editionKey":"initial","title":"Top Prog","classification":"community","ordering":"ranked","scoringSuggested":true,"tags":[],"exclusions":[],"entries":[]}"#,
    )
    .unwrap();

    let curation_id = "d65ee48c-0000-4000-8000-000000001100";
    let import_id = "11111111-1111-4111-8111-111111111111";

    // 1. `admin artwork upload/fetch/owners` for owner kind `curation`.
    let mock = serve(vec![
        capabilities(10_485_760),
        Response::json(r#"{"id":"90000000-0000-4000-8000-000000000001","revision":1}"#),
        Response::json(r#"{"id":"90000000-0000-4000-8000-000000000002","revision":2}"#),
        Response::json(r#"{"items":[],"nextCursor":null}"#),
    ]);
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "artwork",
            "upload",
            "curation",
            curation_id,
            "--file",
            cover_webp.to_str().unwrap(),
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "artwork",
            "fetch",
            "curation",
            curation_id,
            "--url",
            "https://example.com/prog.webp",
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "artwork",
            "owners",
            "--owner-kind",
            "curation",
            "--owner-id",
            curation_id,
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let requests = mock.requests();
    let upload_req = request_text(&requests, 1);
    assert!(upload_req.starts_with(&format!(
        "POST /api/v1/admin/artworks/curation/{curation_id} "
    )));
    assert!(
        upload_req
            .to_ascii_lowercase()
            .contains("content-type: image/webp")
    );
    assert!(request_text(&requests, 2).starts_with(&format!(
        "POST /api/v1/admin/artworks/curation/{curation_id}/fetch "
    )));
    assert!(request_text(&requests, 3).contains("ownerKind=curation"));

    // 2. `admin curation cover-upload` and `admin curation cover-fetch`.
    let mock = serve(vec![
        capabilities(10_485_760),
        Response::json(r#"{"id":"90000000-0000-4000-8000-000000000003","revision":3}"#),
        Response::json(r#"{"id":"90000000-0000-4000-8000-000000000004","revision":4}"#),
    ]);
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "curation",
            "cover-upload",
            curation_id,
            "--file",
            cover_webp.to_str().unwrap(),
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "curation",
            "cover-fetch",
            curation_id,
            "--url",
            "https://example.com/prog.webp",
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));

    // 3. `admin curation import --apply --cover-file --yes` with metadata flags and auto sourceKey slug.
    let detail_clean = serde_json::json!({
        "id": import_id,
        "revision": 1,
        "status": "staged",
        "metadata": {},
        "rows": [{"lineNumber": 2, "printedArtist": "Dream Theater", "printedRelease": "Scenes from a Memory"}],
        "diagnostics": [],
    });
    let mock = serve(vec![
        capabilities(10_485_760),
        Response::json(&format!(
            r#"{{"id":"{import_id}","revision":1,"status":"staged"}}"#
        )),
        Response::json(&detail_clean.to_string()),
        Response::json(&format!(
            r#"{{"curationId":"{curation_id}","editionId":"22222222-2222-4222-8222-222222222222","unchanged":false}}"#
        )),
        Response::json(r#"{"id":"90000000-0000-4000-8000-000000000005","revision":1}"#),
    ]);
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "curation",
            "import",
            "--file",
            csv_file.to_str().unwrap(),
            "--title",
            "100 Greatest Prog Albums",
            "--source-name",
            "Prog Magazine (Cygnus-X1)",
            "--source-url",
            "https://www.cygnus-x1.net/links/rush/prog-08.2014.php",
            "--description",
            "Reader and musician poll",
            "--classification",
            "community",
            "--ordering",
            "ranked",
            "--edition-key",
            "2014",
            "--tag",
            "prog",
            "--apply",
            "--cover-file",
            cover_webp.to_str().unwrap(),
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let result = json_stdout(&out);
    assert_eq!(result["published"]["curationId"], curation_id);
    assert_eq!(
        result["cover"]["id"],
        "90000000-0000-4000-8000-000000000005"
    );
    let requests = mock.requests();
    let import_req = request_text(&requests, 1);
    assert!(import_req.contains(r#""sourceKey":"prog-magazine-cygnus-x1""#));
    assert!(import_req.contains(r#""curationKey":"100-greatest-prog-albums""#));
    assert!(import_req.contains(r#""editionKey":"2014""#));
    assert!(import_req.contains(r#""classification":"community""#));
    assert!(import_req.contains(r#""ordering":"ranked""#));
    assert!(
        request_text(&requests, 2)
            .starts_with(&format!("GET /api/v1/admin/curation-imports/{import_id} "))
    );
    assert!(request_text(&requests, 3).starts_with(&format!(
        "POST /api/v1/admin/curation-imports/{import_id}/apply "
    )));
    assert!(request_text(&requests, 4).starts_with(&format!(
        "POST /api/v1/admin/artworks/curation/{curation_id} "
    )));

    // 4. `admin curation import --apply --yes` stops before `/apply` when diagnostics exist.
    let detail_dirty = serde_json::json!({
        "id": import_id,
        "revision": 1,
        "status": "staged",
        "metadata": {},
        "rows": [{"lineNumber": 2, "diagnostic": "invalid_year (2002-2003)"}],
        "diagnostics": [],
    });
    let mock = serve(vec![
        Response::json(&format!(
            r#"{{"id":"{import_id}","revision":1,"status":"staged"}}"#
        )),
        Response::json(&detail_dirty.to_string()),
    ]);
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "curation",
            "import",
            "--file",
            csv_file.to_str().unwrap(),
            "--apply",
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_ne!(out.status.code(), Some(0));
    assert!(stderr(&out).contains(import_id));
    assert_eq!(mock.requests().len(), 2);

    // 5. `admin curation apply --cover-url` fetches the cover after applying, and JSON file import omits outer metadata.
    let mock = serve(vec![
        Response::json(&format!(
            r#"{{"curationId":"{curation_id}","editionId":"22222222-2222-4222-8222-222222222222","unchanged":false}}"#
        )),
        Response::json(r#"{"id":"90000000-0000-4000-8000-000000000006","revision":1}"#),
        Response::json(&format!(
            r#"{{"id":"{import_id}","revision":1,"status":"staged"}}"#
        )),
    ]);
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "curation",
            "apply",
            import_id,
            "--revision",
            "1",
            "--cover-url",
            "https://example.com/prog.webp",
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        json_stdout(&out)["cover"]["id"],
        "90000000-0000-4000-8000-000000000006"
    );
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "curation",
            "import",
            "--file",
            portable_json.to_str().unwrap(),
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let json_import_req = request_text(&mock.requests(), 2);
    assert!(json_import_req.contains(r#""inputKind":"json""#));
    assert!(!json_import_req.contains(r#""metadata":"#));
}
