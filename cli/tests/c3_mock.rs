//! Fast C3 transport/command tests against a controlled loopback server.
//! These are not real-service qualification; the live harness covers that.
mod common;

use common::*;
use serde_json::{Value, json};

fn artifact() -> String {
    std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/contracts/openapi/v1/openapi.json"
    ))
    .expect("vendored OpenAPI artifact")
}

fn openapi() -> Response {
    Response::json(&artifact())
}

fn capabilities() -> Response {
    Response::json(
        r#"{"apiVersion":"v1","serverVersion":"0.0.0","authentication":["bearer"],"maxPageSize":100,"rangeStreaming":true,"streamValidator":"sha256","playPolicyRevision":1,"playMinimumPlayedMs":30000,"playMinimumFractionBasisPoints":5000,"futureAdditive":true}"#,
    )
}

fn token_env() -> Vec<(&'static str, &'static str)> {
    vec![(
        "MELODEE_AUTOMATION_TOKEN",
        "0123456789abcdef0123456789abcdef",
    )]
}

fn request_text(requests: &[Vec<u8>], index: usize) -> String {
    String::from_utf8_lossy(&requests[index]).into_owned()
}

#[test]
fn server_status_negotiates_the_pinned_contract_without_a_token() {
    let mock = serve(vec![
        Response::json(r#"{"status":"ok","service":"melodee-api","version":"0.0.0"}"#),
        openapi(),
    ]);
    let out = run(&["--server", &mock.url, "-o", "json", "server", "status"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let value = json_stdout(&out);
    let provenance: Value = serde_json::from_str(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/contracts/openapi/PROVENANCE.json"
        ))
        .expect("vendored provenance"),
    )
    .expect("valid provenance json");
    assert_eq!(value["contract"]["compatible"], true);
    assert_eq!(
        value["contract"]["server_version"],
        provenance["contractVersion"]
    );
    assert_eq!(value["contract"]["api_major"], 1);
    assert_eq!(value["authenticated"], false);
    assert_eq!(value["readiness_verified"], false);
    assert_eq!(mock.requests().len(), 2);
}

#[test]
fn capabilities_and_search_use_the_published_paths_and_encode_the_query() {
    let mock = serve(vec![
        capabilities(),
        Response::json(
            r#"{"artists":[{"id":"11111111-1111-4111-8111-111111111111","name":"Example & Friends"}],"releases":[],"tracks":[{"id":"33333333-3333-4333-8333-333333333333","title":"This is \"SPECIAL\" — 夜の道","durationMs":1000,"favorite":true}]}"#,
        ),
    ]);
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "search",
            "This is \"SPECIAL\" & 夜の道?",
            "--limit",
            "10",
        ],
        &token_env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let value = json_stdout(&out);
    assert_eq!(value["tracks"][0]["title"], "This is \"SPECIAL\" — 夜の道");
    assert_eq!(value["artists"][0]["name"], "Example & Friends");
    let requests = mock.requests();
    let search = request_text(&requests, 1);
    assert!(search.starts_with("GET /api/v1/search?"), "{search}");
    assert!(search.contains("limit=10"), "{search}");
    assert!(
        !search.contains(" 夜") && !search.contains(" & "),
        "query was not encoded: {search}"
    );
}

#[test]
fn list_pagination_and_scalar_fields_are_typed() {
    let mock = serve(vec![
        capabilities(),
        Response::json(
            r#"{"items":[{"id":"22222222-2222-4222-8222-222222222222","title":"Release","kind":"real","classification":"studio","originalYear":2001,"revision":3,"mainArtist":{"id":"11111111-1111-4111-8111-111111111111","name":"Artist"}}],"nextCursor":"next-page"}"#,
        ),
    ]);
    let out = run_with_env(
        &[
            "--server", &mock.url, "-o", "json", "release", "list", "--limit", "2",
        ],
        &token_env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let value = json_stdout(&out);
    assert_eq!(value["items"][0]["revision"], 3);
    assert_eq!(value["next_cursor"], "next-page");
    let requests = mock.requests();
    assert!(
        request_text(&requests, 1).contains("limit=2"),
        "{}",
        request_text(&requests, 1)
    );
}

#[test]
fn release_and_track_detail_accept_the_observed_membership_shape() {
    let mock = serve(vec![
        capabilities(),
        Response::json(
            r#"{"id":"22222222-2222-4222-8222-222222222222","title":"R","kind":"real","classification":"studio","originalYear":2001,"revision":1,"mainArtist":{"id":"11111111-1111-4111-8111-111111111111","name":"A"},"tracks":[{"id":"44444444-4444-4444-8444-444444444444","discNumber":1,"position":1,"isAddition":false,"track":{"id":"33333333-3333-4333-8333-333333333333","title":"T"}}]}"#,
        ),
    ]);
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "release",
            "show",
            "22222222-2222-4222-8222-222222222222",
        ],
        &token_env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let value = json_stdout(&out);
    assert_eq!(
        value["tracks"][0]["track"]["id"],
        "33333333-3333-4333-8333-333333333333"
    );
    assert!(value["tracks"][0]["track"].get("favorite").is_none());

    let mock = serve(vec![
        capabilities(),
        Response::json(
            r#"{"id":"33333333-3333-4333-8333-333333333333","title":"T","favorite":true,"preferredAsset":{"id":"p1","format":"mp3","digest":"abc","playable":true,"streamUrl":"/api/v1/tracks/t1/stream?asset=p1"}}"#,
        ),
    ]);
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "track",
            "show",
            "33333333-3333-4333-8333-333333333333",
        ],
        &token_env(),
        &[],
    );
    let value = json_stdout(&out);
    assert_eq!(value["track"]["favorite"], true);
    assert_eq!(value["preferred_asset"]["digest"], "abc");
}

#[test]
fn favorite_mutations_and_state_are_explicit() {
    for (method, expected, args) in [
        (
            "PUT",
            true,
            vec!["favorite", "add", "33333333-3333-4333-8333-333333333333"],
        ),
        (
            "DELETE",
            false,
            vec!["favorite", "remove", "33333333-3333-4333-8333-333333333333"],
        ),
    ] {
        let body = json!({"trackId":"33333333-3333-4333-8333-333333333333","favorite":expected})
            .to_string();
        let mock = serve(vec![capabilities(), Response::json(&body)]);
        let mut argv = vec!["--server", &mock.url, "-o", "json"];
        argv.extend(args);
        let out = run_with_env(&argv, &token_env(), &[]);
        assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
        let value = json_stdout(&out);
        assert_eq!(
            value["favorite"]["trackId"],
            "33333333-3333-4333-8333-333333333333"
        );
        assert_eq!(value["favorite"]["favorite"], expected);
        let requests = mock.requests();
        let mutation = request_text(&requests, 1);
        assert!(
            mutation.starts_with(&format!(
                "{method} /api/v1/tracks/33333333-3333-4333-8333-333333333333/favorite"
            )),
            "{mutation}"
        );
    }
}

#[test]
fn server_errors_preserve_code_status_and_request_id() {
    let mock = serve(vec![
        capabilities(),
        Response::json(
            r#"{"error":{"code":"forbidden","message":"catalog.favorite.write scope required"}}"#,
        )
        .status("403 Forbidden")
        .header("X-Request-Id", "corr-42"),
    ]);
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "favorite",
            "add",
            "33333333-3333-4333-8333-333333333333",
        ],
        &token_env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(6));
    let error: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(error["code"], "AUTH_ERROR");
    assert_eq!(error["server_code"], "forbidden");
    assert_eq!(error["http_status"], 403);
    assert_eq!(error["request_id"], "corr-42");
    assert!(!stderr(&out).contains("0123456789abcdef"));
}

#[test]
fn missing_token_invalid_json_and_wrong_major_fail_actionably() {
    let out = run(&[
        "--server",
        "http://127.0.0.1:1",
        "-o",
        "json",
        "favorite",
        "list",
    ]);
    assert_eq!(out.status.code(), Some(3));
    assert!(stderr(&out).contains("auth login"));

    let mock = serve(vec![Response::json("not-json")]);
    let out = run_with_env(
        &["--server", &mock.url, "-o", "json", "favorite", "list"],
        &token_env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(7));

    let wrong = json!({"openapi":"3.1.0","info":{"version":"2.0.0"},"x-melodee-api-major":"2"});
    let mock = serve(vec![
        Response::json(r#"{"status":"ok","service":"melodee-api","version":"0"}"#),
        Response::json(&wrong.to_string()),
    ]);
    let out = run(&["--server", &mock.url, "-o", "json", "server", "status"]);
    assert_eq!(out.status.code(), Some(7));
    assert!(stderr(&out).contains("incompatible") || stderr(&out).contains("major"));
}

#[test]
fn authenticated_http_is_refused_for_non_loopback_origins() {
    let out = run_with_env(
        &[
            "--server",
            "http://192.0.2.10:1",
            "-o",
            "json",
            "favorite",
            "list",
        ],
        &token_env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(3));
    assert!(stderr(&out).contains("HTTPS"));
}

#[test]
fn token_file_is_accepted_only_with_private_permissions() {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("token");
        std::fs::write(&path, "0123456789abcdef0123456789abcdef\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        let mock = serve(vec![openapi(), capabilities()]);
        let out = run(&[
            "--server",
            &mock.url,
            "--token-file",
            path.to_str().unwrap(),
            "-o",
            "json",
            "server",
            "capabilities",
        ]);
        assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        let out = run(&[
            "--server",
            &mock.url,
            "--token-file",
            path.to_str().unwrap(),
            "server",
            "capabilities",
        ]);
        assert_eq!(out.status.code(), Some(3));
        assert!(!stderr(&out).contains("0123456789abcdef"));
    }
}

#[test]
fn unavailable_server_is_a_transport_error() {
    let out = run(&[
        "--server",
        "http://127.0.0.1:1",
        "--timeout-secs",
        "1",
        "-o",
        "json",
        "server",
        "status",
    ]);
    assert_eq!(out.status.code(), Some(6));
    assert!(out.stdout.is_empty());
}

#[test]
fn table_and_csv_project_list_results() {
    let mock = serve(vec![
        capabilities(),
        Response::json(
            r#"{"items":[{"id":"11111111-1111-4111-8111-111111111111","name":"Artist One"}],"nextCursor":"c2"}"#,
        ),
    ]);
    let out = run_with_env(
        &["--server", &mock.url, "artist", "list"],
        &token_env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(
        text.contains("id")
            && text.contains("11111111-1111-4111-8111-111111111111")
            && text.contains("next_cursor")
    );
    let mock = serve(vec![
        capabilities(),
        Response::json(
            r#"{"items":[{"id":"11111111-1111-4111-8111-111111111111","name":"Artist One"}],"nextCursor":"c2"}"#,
        ),
    ]);
    let out = run_with_env(
        &["--server", &mock.url, "-o", "csv", "artist", "list"],
        &token_env(),
        &[],
    );
    let text = stdout(&out);
    assert!(text.starts_with("id,name\n"), "{text}");
    assert!(text.contains("11111111-1111-4111-8111-111111111111,Artist One"));
}

#[test]
fn authenticated_requests_do_not_follow_redirects_or_leak_the_token() {
    let mock = serve(vec![
        Response::json("")
            .status("302 Found")
            .header("Location", "/api/v1/capabilities"),
        capabilities(),
    ]);
    let out = run_with_env(
        &["--server", &mock.url, "-o", "json", "favorite", "list"],
        &token_env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(6));
    assert!(!stderr(&out).contains("0123456789abcdef"));
    assert_eq!(mock.requests().len(), 1);
}

#[test]
fn missing_required_capability_fields_are_contract_errors() {
    let mock = serve(vec![Response::json(r#"{"apiVersion":"v1"}"#)]);
    let out = run_with_env(
        &["--server", &mock.url, "-o", "json", "favorite", "list"],
        &token_env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(7));
    assert!(out.stdout.is_empty());
}

#[test]
fn search_table_and_csv_are_typed_projections() {
    let body = r#"{"artists":[{"id":"11111111-1111-4111-8111-111111111111","name":"Artist"}],"releases":[{"id":"22222222-2222-4222-8222-222222222222","title":"Release","kind":"real","classification":"studio","originalYear":2001,"revision":1,"mainArtist":{"id":"11111111-1111-4111-8111-111111111111","name":"Artist"}}],"tracks":[{"id":"33333333-3333-4333-8333-333333333333","title":"Track","durationMs":1,"favorite":true}]}"#;
    let mock = serve(vec![capabilities(), Response::json(body)]);
    let out = run_with_env(&["--server", &mock.url, "search", "x"], &token_env(), &[]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(
        text.contains("type") && text.contains("33333333-3333-4333-8333-333333333333"),
        "{text}"
    );

    let mock = serve(vec![capabilities(), Response::json(body)]);
    let out = run_with_env(
        &["--server", &mock.url, "-o", "csv", "search", "x"],
        &token_env(),
        &[],
    );
    let text = stdout(&out);
    assert!(text.starts_with("type,id,"), "{text}");
    assert!(
        text.contains("track,33333333-3333-4333-8333-333333333333,,Track"),
        "{text}"
    );
}

#[test]
fn auth_status_reports_explicit_source_without_leaking_and_login_refuses_it() {
    let status = run_with_env(
        &[
            "--server",
            "http://127.0.0.1:1",
            "-o",
            "json",
            "auth",
            "status",
        ],
        &token_env(),
        &[],
    );
    assert_eq!(status.status.code(), Some(0));
    let value = json_stdout(&status);
    assert_eq!(value["authenticated"], true);
    assert_eq!(value["source"], "environment");
    assert!(!stdout(&status).contains("0123456789abcdef"));

    let login = run_with_env(
        &["--server", "http://127.0.0.1:1", "auth", "login"],
        &token_env(),
        &[],
    );
    assert_eq!(login.status.code(), Some(3));
    assert!(stdout(&login).is_empty());
    assert!(stderr(&login).contains("explicit token source"));

    let logout = run_with_env(
        &["--server", "http://127.0.0.1:1", "auth", "logout"],
        &token_env(),
        &[],
    );
    assert_eq!(logout.status.code(), Some(3));
    assert!(stderr(&logout).contains("not managed by auth logout"));
}

#[test]
fn artist_show_uses_the_published_detail_path_and_page_parameters() {
    let mock = serve(vec![
        capabilities(),
        Response::json(
            r#"{"id":"11111111-1111-4111-8111-111111111111","name":"Björk","kind":"person","sortName":"Björk","revision":4,"aliases":[{"name":"Björk Guðmundsdóttir","scope":"credit"}],"releases":{"items":[],"nextCursor":null},"releaseCount":8,"trackCreditCount":12}"#,
        ),
    ]);
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "artist",
            "show",
            "11111111-1111-4111-8111-111111111111",
            "--limit",
            "2",
        ],
        &token_env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let value = json_stdout(&out);
    assert_eq!(
        value["artist"]["id"],
        "11111111-1111-4111-8111-111111111111"
    );
    assert_eq!(value["artist"]["releaseCount"], 8);
    assert_eq!(value["artist"]["aliases"][0]["scope"], "credit");
    let requests = mock.requests();
    assert_eq!(requests.len(), 2);
    let request = request_text(&requests, 1);
    assert!(
        request.starts_with(
            "GET /api/v1/artists/11111111-1111-4111-8111-111111111111?limit=2 HTTP/1.1"
        ),
        "{request}"
    );
}
