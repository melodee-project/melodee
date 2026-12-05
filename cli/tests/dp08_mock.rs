//! DP-08 dynamic-playlist CLI parity tests (L01–L09 as practical) against the
//! controlled loopback fixture. The real API-backed create→preview→export→
//! import→state→delete round trip (L10) lives in the disposable live harness;
//! these tests prove exact routes, bodies, ordering, bounds and diagnostics
//! without a database or external lookup.

mod common;

use common::*;
use serde_json::{Value, json};

const PLAYLIST: &str = "33333333-3333-4333-8333-333333333333";
const TRACK: &str = "11111111-1111-4111-8111-111111111111";
const EVALUATION: &str = "99999999-9999-4999-8999-999999999999";
const PLAN: &str = "66666666-6666-4666-8666-666666666666";

fn env() -> Vec<(&'static str, &'static str)> {
    vec![(
        "MELODEE_AUTOMATION_TOKEN",
        "0123456789abcdef0123456789abcdef",
    )]
}

fn request_text(requests: &[Vec<u8>], index: usize) -> String {
    String::from_utf8_lossy(&requests[index]).into_owned()
}

fn body_of(request: &str) -> Value {
    let (_, body) = request.split_once("\r\n\r\n").expect("request body");
    serde_json::from_str(body).expect("JSON request body")
}

fn metadata(overrides: &str) -> String {
    format!(
        r#"{{"id":"{PLAYLIST}","ownerId":"77777777-7777-4777-8777-777777777777","managementScope":"personal","title":"Mix","description":"desc","kind":"dynamic","visibility":"private","isActive":true,"mqlVersion":"mql/1","mqlQuery":"preference.favorite = true","resultPolicy":{{"order":"random","maxTracks":100}},"revision":2,"updatedAtMillis":1,"artworkUrl":null,"permissions":{{"canEdit":true,"canDelete":true,"canActivate":true,"canEvaluate":true,"canPreviewDraft":true,"canExportDefinition":true,"canExportSnapshot":true,"canCopy":true,"canManageArtwork":true}}{overrides}}}"#
    )
}

fn snapshot_body(entries: &str) -> String {
    format!(
        r#"{{"schema":"melodee-playlist-snapshot/1","kind":"static","source":{{"namespace":"melodee","instance":"server-a","id":"{PLAYLIST}","revision":4}},"evaluationId":"{EVALUATION}","evaluatedAtMillis":1,"exportedAtMillis":2,"selectionMode":"explicit","resultPolicy":{{"order":"random","maxTracks":2}},"entries":[{}]}}"#,
        entries
    )
}

fn temp_file(name: &str, contents: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, contents).unwrap();
    (dir, path)
}

#[test]
fn l01_definition_create_update_and_scope_route_exact_bodies() {
    let catalog_metadata = metadata("").replace(
        "\"managementScope\":\"personal\"",
        "\"managementScope\":\"catalog\"",
    );
    let mock = serve(vec![
        Response::json(&format!(
            r#"{{"playlistId":"{PLAYLIST}","revision":1,"replayed":false}}"#
        ))
        .status("201 Created"),
        Response::json(&format!(
            r#"{{"playlistId":"{PLAYLIST}","revision":1,"replayed":false}}"#
        ))
        .status("201 Created"),
        Response::json(&catalog_metadata),
        Response::json(&metadata("").replace("\"revision\":2", "\"revision\":3")),
    ]);
    let personal = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "create",
            "--title",
            "Favorites",
            "--kind",
            "dynamic",
            "--mql",
            "preference.favorite = true",
            "--scope",
            "personal",
            "--order",
            "random",
            "--max-tracks",
            "100",
            "--active",
            "false",
            "--visibility",
            "public",
            "--idempotency-key",
            "create-1",
        ],
        &env(),
        &[],
    );
    assert_eq!(personal.status.code(), Some(0), "{}", stderr(&personal));
    let catalog = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "create",
            "--title",
            "Catalog",
            "--kind",
            "dynamic",
            "--mql",
            "preference.rating > 0",
            "--scope",
            "catalog",
            "--order",
            "random",
            "--max-tracks",
            "50",
            "--active",
            "true",
            "--idempotency-key",
            "create-2",
        ],
        &env(),
        &[],
    );
    assert_eq!(catalog.status.code(), Some(0), "{}", stderr(&catalog));
    let updated = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "update",
            PLAYLIST,
            "--revision",
            "2",
            "--scope",
            "catalog",
            "--title",
            "Renamed",
            "--order",
            "title_asc",
            "--max-tracks",
            "25",
        ],
        &env(),
        &[],
    );
    assert_eq!(updated.status.code(), Some(0), "{}", stderr(&updated));
    let requests = mock.requests();
    let personal = request_text(&requests, 0);
    assert!(personal.contains("POST /api/v1/playlists/definitions"));
    assert!(
        personal
            .to_ascii_lowercase()
            .contains("idempotency-key: create-1")
    );
    let body = body_of(&personal);
    assert_eq!(body["title"], "Favorites");
    assert_eq!(body["mqlVersion"], "mql/1");
    assert_eq!(body["mqlQuery"], "preference.favorite = true");
    assert_eq!(body["resultPolicy"]["order"], "random");
    assert_eq!(body["resultPolicy"]["maxTracks"], 100);
    assert_eq!(body["isActive"], false);
    assert_eq!(body["visibility"], "public");
    assert!(body.get("kind").is_none(), "definition route fixes kind");
    let catalog = request_text(&requests, 1);
    assert!(catalog.contains("POST /api/v1/admin/dynamic-playlists"));
    assert!(
        catalog
            .to_ascii_lowercase()
            .contains("idempotency-key: create-2")
    );
    assert_eq!(body_of(&catalog)["resultPolicy"]["maxTracks"], 50);
    let update_read = request_text(&requests, 2);
    assert!(update_read.contains(&format!("GET /api/v1/admin/dynamic-playlists/{PLAYLIST}")));
    let update = request_text(&requests, 3);
    assert!(update.contains(&format!("PUT /api/v1/admin/dynamic-playlists/{PLAYLIST}")));
    let body = body_of(&update);
    assert_eq!(body["revision"], 2);
    assert_eq!(body["title"], "Renamed");
    assert_eq!(body["mqlQuery"], "preference.favorite = true");
    assert_eq!(body["resultPolicy"]["order"], "title_asc");
    assert_eq!(body["resultPolicy"]["maxTracks"], 25);
}

#[test]
fn l01_legacy_create_and_update_defaults_remain_compatible() {
    let mock = serve(vec![
        Response::json(&format!(
            r#"{{"id":"{PLAYLIST}","title":"Live","kind":"concert","revision":1}}"#
        ))
        .status("201 Created"),
        Response::json(&format!(
            r#"{{"id":"{PLAYLIST}","title":"Renamed","kind":"concert","revision":2}}"#
        )),
    ]);
    let created = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "create",
            "--title",
            "Live",
            "--kind",
            "concert",
            "--concert-date",
            "2026-12-31",
        ],
        &env(),
        &[],
    );
    assert_eq!(created.status.code(), Some(0), "{}", stderr(&created));
    let updated = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "update",
            PLAYLIST,
            "--revision",
            "1",
            "--title",
            "Renamed",
        ],
        &env(),
        &[],
    );
    assert_eq!(updated.status.code(), Some(0), "{}", stderr(&updated));
    let requests = mock.requests();
    let create = request_text(&requests, 0);
    assert!(create.contains("POST /api/v1/playlists HTTP/1.1"));
    let body = body_of(&create);
    assert_eq!(body["kind"], "concert");
    assert_eq!(body["concert"]["date"], "2026-12-31");
    assert!(body.get("resultPolicy").is_none());
    assert!(body.get("isActive").is_none());
    let update = request_text(&requests, 1);
    assert!(update.contains(&format!("PUT /api/v1/playlists/{PLAYLIST}")));
    let body = body_of(&update);
    assert_eq!(body["revision"], 1);
    assert_eq!(body["title"], "Renamed");
    assert!(body.get("resultPolicy").is_none());
}

#[test]
fn l02_list_show_metadata_and_state_filters_do_not_evaluate() {
    let mock = serve(vec![
        Response::json(r#"{"items":[],"nextCursor":null}"#),
        Response::json(r#"{"items":[],"nextCursor":null}"#),
        Response::json(r#"{"items":[],"nextCursor":null}"#),
        Response::json(&metadata("")),
        Response::json(&metadata("")),
        Response::json(&metadata("")),
    ]);
    let personal = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "list",
            "--scope",
            "personal",
            "--view",
            "mine",
            "--state",
            "inactive",
            "--visibility",
            "private",
            "--order",
            "random",
            "--list-sort",
            "updated_desc",
            "--q",
            "Rock",
            "--limit",
            "10",
        ],
        &env(),
        &[],
    );
    assert_eq!(personal.status.code(), Some(0), "{}", stderr(&personal));
    let catalog = run_with_env(
        &[
            "--server", &mock.url, "-o", "json", "playlist", "list", "--scope", "catalog",
            "--state", "all",
        ],
        &env(),
        &[],
    );
    assert_eq!(catalog.status.code(), Some(0), "{}", stderr(&catalog));
    let legacy = run_with_env(
        &["--server", &mock.url, "-o", "json", "playlist", "list"],
        &env(),
        &[],
    );
    assert_eq!(legacy.status.code(), Some(0), "{}", stderr(&legacy));
    let show = run_with_env(
        &[
            "--server", &mock.url, "-o", "json", "playlist", "show", PLAYLIST, "--scope",
            "personal",
        ],
        &env(),
        &[],
    );
    assert_eq!(show.status.code(), Some(0), "{}", stderr(&show));
    let show_catalog = run_with_env(
        &[
            "--server", &mock.url, "-o", "json", "playlist", "show", PLAYLIST, "--scope", "catalog",
        ],
        &env(),
        &[],
    );
    assert_eq!(
        show_catalog.status.code(),
        Some(0),
        "{}",
        stderr(&show_catalog)
    );
    let default_show = run_with_env(
        &[
            "--server", &mock.url, "-o", "json", "playlist", "show", PLAYLIST,
        ],
        &env(),
        &[],
    );
    assert_eq!(
        default_show.status.code(),
        Some(0),
        "{}",
        stderr(&default_show)
    );
    assert_eq!(json_stdout(&default_show)["kind"], "dynamic");
    let requests = mock.requests();
    let personal = request_text(&requests, 0);
    assert!(personal.contains("GET /api/v1/playlists/definitions?"));
    for expected in [
        "view=mine",
        "state=inactive",
        "visibility=private",
        "order=random",
        "listSort=updated_desc",
        "q=Rock",
        "limit=10",
    ] {
        assert!(
            personal.contains(expected),
            "missing {expected}: {personal}"
        );
    }
    assert!(request_text(&requests, 1).contains("GET /api/v1/admin/dynamic-playlists?"));
    assert!(request_text(&requests, 2).contains("GET /api/v1/playlists HTTP/1.1"));
    assert!(
        request_text(&requests, 3).contains(&format!("GET /api/v1/playlists/{PLAYLIST}/metadata"))
    );
    assert!(
        request_text(&requests, 4)
            .contains(&format!("GET /api/v1/admin/dynamic-playlists/{PLAYLIST}"))
    );
    assert!(
        request_text(&requests, 5).contains(&format!("GET /api/v1/playlists/{PLAYLIST}/metadata"))
    );
    for request in &requests {
        let text = String::from_utf8_lossy(request);
        assert!(!text.contains("/evaluations"));
        assert!(!text.contains(&format!("GET /api/v1/playlists/{PLAYLIST} HTTP")));
    }
}

#[test]
fn l01_activate_and_deactivate_send_explicit_desired_state() {
    let mock = serve(vec![
        Response::json(r#"{"revision":4}"#),
        Response::json(r#"{"revision":5}"#),
    ]);
    let activated = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "activate",
            PLAYLIST,
            "--revision",
            "3",
        ],
        &env(),
        &[],
    );
    assert_eq!(activated.status.code(), Some(0), "{}", stderr(&activated));
    let deactivated = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "deactivate",
            PLAYLIST,
            "--revision",
            "4",
            "--scope",
            "catalog",
        ],
        &env(),
        &[],
    );
    assert_eq!(
        deactivated.status.code(),
        Some(0),
        "{}",
        stderr(&deactivated)
    );
    let requests = mock.requests();
    let personal = body_of(&request_text(&requests, 0));
    assert_eq!(personal["revision"], 3);
    assert_eq!(personal["isActive"], true);
    let catalog = body_of(&request_text(&requests, 1));
    assert_eq!(catalog["revision"], 4);
    assert_eq!(catalog["isActive"], false);
    assert!(request_text(&requests, 1).contains(&format!(
        "PUT /api/v1/admin/dynamic-playlists/{PLAYLIST}/active"
    )));
}

#[test]
fn l02_saved_and_draft_previews_forward_server_validation() {
    let draft = json!({
        "schema": "melodee-dynamic-playlist/1",
        "source": {"namespace": "legacy-csharp", "instance": "fixture", "id": "x"},
        "title": "Your Favorites",
        "kind": "dynamic",
        "visibility": "public",
        "isActive": true,
        "mqlVersion": "mql/1",
        "mqlQuery": "starred:true",
        "resultPolicy": {"order": "random", "maxTracks": 100}
    });
    let (_dir, path) = temp_file("draft.json", &serde_json::to_vec(&draft).unwrap());
    let page = r#"{"evaluationId":"99999999-9999-4999-8999-999999999999","sourcePlaylistId":"33333333-3333-4333-8333-333333333333","revision":7,"evaluatedAtMillis":1,"expiresAtMillis":2,"mode":"automatic","appliedPolicy":{"order":"random","maxTracks":100},"resultCount":0,"hasMoreMatches":false,"knownDurationMillis":0,"unknownDurationCount":0,"items":[]}"#;
    let mock = serve(vec![
        Response::json(page).status("201 Created"),
        Response::json(page),
        Response::json(page),
    ]);
    let saved = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "preview",
            PLAYLIST,
            "--revision",
            "7",
            "--mode",
            "automatic",
            "--page-size",
            "25",
        ],
        &env(),
        &[],
    );
    assert_eq!(saved.status.code(), Some(0), "{}", stderr(&saved));
    let personal = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "preview",
            "--file",
            path.to_str().unwrap(),
            "--scope",
            "personal",
            "--mode",
            "explicit",
            "--page-size",
            "10",
        ],
        &env(),
        &[],
    );
    assert_eq!(personal.status.code(), Some(0), "{}", stderr(&personal));
    let catalog = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "preview",
            "--file",
            path.to_str().unwrap(),
            "--scope",
            "catalog",
            "--page-size",
            "5",
        ],
        &env(),
        &[],
    );
    assert_eq!(catalog.status.code(), Some(0), "{}", stderr(&catalog));
    let requests = mock.requests();
    let saved = request_text(&requests, 0);
    assert!(saved.contains(&format!("POST /api/v1/playlists/{PLAYLIST}/evaluations")));
    let body = body_of(&saved);
    assert_eq!(body["revision"], 7);
    assert_eq!(body["mode"], "automatic");
    assert_eq!(body["pageSize"], 25);
    let personal = request_text(&requests, 1);
    assert!(personal.contains("POST /api/v1/playlists/preview"));
    let body = body_of(&personal);
    assert_eq!(body["mqlQuery"], "starred:true", "server owns validation");
    assert_eq!(body["resultPolicy"]["maxTracks"], 100);
    assert_eq!(body["mode"], "explicit");
    assert_eq!(body["pageSize"], 10);
    assert!(body.get("schema").is_none());
    assert!(body.get("source").is_none());
    let catalog = request_text(&requests, 2);
    assert!(catalog.contains("POST /api/v1/admin/dynamic-playlists/preview"));
    assert_eq!(body_of(&catalog)["pageSize"], 5);
}

#[test]
fn l03_definition_import_uses_server_plans_and_acknowledgements() {
    let native = r#"{"schema":"melodee-dynamic-playlist/1","source":{"namespace":"melodee","instance":"server-a","id":"33333333-3333-4333-8333-333333333333"},"title":"Mix","kind":"dynamic","visibility":"public","isActive":true,"mqlVersion":"mql/1","mqlQuery":"preference.favorite = true","resultPolicy":{"order":"random","maxTracks":100}}"#;
    let legacy = r#"{"id":"d2d78711-bd46-46a3-8c6d-c9633ee300bc","isEnabled":true,"name":"Your Favorite Tracks","comment":"Tracks you have favorited (starred).","isPublic":true,"forUserId":null,"songSelectionWhere":"us.\"UserId\" = %userId% AND us.\"IsStarred\"","songSelectionOrder":"RANDOM()","songLimit":100}"#;
    let (_native_dir, native_path) = temp_file("native.json", native.as_bytes());
    let (_legacy_dir, legacy_path) = temp_file("legacy.json", legacy.as_bytes());
    let preview = r#"{"planId":"66666666-6666-4666-8666-666666666666","expiresAtMillis":1,"normalizedDefinition":null,"source":null,"decision":"create","differences":[],"warnings":[],"requiredAcknowledgements":["default_result_policy"],"errors":[],"canApply":true}"#;
    let applied =
        r#"{"playlistId":"33333333-3333-4333-8333-333333333333","revision":1,"replayed":false}"#;
    let mock = serve(vec![
        Response::json(preview),
        Response::json(preview),
        Response::json(preview),
        Response::json(preview),
        Response::json(applied),
        Response::json(applied),
    ]);
    let native_preview = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "import",
            native_path.to_str().unwrap(),
            "--format",
            "definition",
            "--scope",
            "personal",
            "--mode",
            "create",
            "--preview",
        ],
        &env(),
        &[],
    );
    assert_eq!(
        native_preview.status.code(),
        Some(0),
        "{}",
        stderr(&native_preview)
    );
    let legacy_preview = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "import",
            legacy_path.to_str().unwrap(),
            "--format",
            "definition",
            "--scope",
            "catalog",
            "--mode",
            "create",
            "--source-namespace",
            "legacy-csharp",
            "--source-instance",
            "dynamic-playlist-example-fixture",
            "--preview",
        ],
        &env(),
        &[],
    );
    assert_eq!(
        legacy_preview.status.code(),
        Some(0),
        "{}",
        stderr(&legacy_preview)
    );
    let replace_preview = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "import",
            native_path.to_str().unwrap(),
            "--format",
            "definition",
            "--scope",
            "personal",
            "--mode",
            "replace",
            "--playlist",
            PLAYLIST,
            "--revision",
            "4",
            "--preview",
        ],
        &env(),
        &[],
    );
    assert_eq!(
        replace_preview.status.code(),
        Some(0),
        "{}",
        stderr(&replace_preview)
    );
    let copy_preview = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "import",
            native_path.to_str().unwrap(),
            "--format",
            "definition",
            "--scope",
            "personal",
            "--mode",
            "copy",
            "--preview",
        ],
        &env(),
        &[],
    );
    assert_eq!(
        copy_preview.status.code(),
        Some(0),
        "{}",
        stderr(&copy_preview)
    );
    let applied = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "import",
            "--format",
            "definition",
            "--scope",
            "personal",
            "--plan",
            PLAN,
            "--apply",
            "--idempotency-key",
            "apply-1",
            "--ack",
            "default_result_policy",
            "--ack",
            "community_ratings_opt_in_only",
        ],
        &env(),
        &[],
    );
    assert_eq!(applied.status.code(), Some(0), "{}", stderr(&applied));
    let catalog_apply = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "import",
            "--format",
            "definition",
            "--scope",
            "catalog",
            "--plan",
            PLAN,
            "--apply",
            "--idempotency-key",
            "apply-2",
        ],
        &env(),
        &[],
    );
    assert_eq!(
        catalog_apply.status.code(),
        Some(0),
        "{}",
        stderr(&catalog_apply)
    );
    let requests = mock.requests();
    let native_preview = request_text(&requests, 0);
    assert!(native_preview.contains("POST /api/v1/playlists/definition-imports/preview"));
    let body = body_of(&native_preview);
    assert_eq!(body["mode"], "create");
    assert!(body.get("sourceOverride").is_none());
    assert_eq!(body["document"]["mqlQuery"], "preference.favorite = true");
    let legacy_preview = request_text(&requests, 1);
    assert!(legacy_preview.contains("POST /api/v1/admin/dynamic-playlists/imports/preview"));
    let body = body_of(&legacy_preview);
    assert_eq!(body["sourceOverride"]["namespace"], "legacy-csharp");
    assert_eq!(
        body["sourceOverride"]["instance"],
        "dynamic-playlist-example-fixture"
    );
    let replace = request_text(&requests, 2);
    assert!(replace.contains("POST /api/v1/playlists/definition-imports/preview"));
    let body = body_of(&replace);
    assert_eq!(body["mode"], "replace");
    assert_eq!(body["targetPlaylistId"], PLAYLIST);
    assert_eq!(body["revision"], 4);
    let copy = request_text(&requests, 3);
    assert!(copy.contains("POST /api/v1/playlists/definition-imports/preview"));
    let body = body_of(&copy);
    assert_eq!(body["mode"], "copy");
    assert!(body.get("targetPlaylistId").is_none());
    let applied = request_text(&requests, 4);
    assert!(applied.contains(&format!(
        "POST /api/v1/playlists/definition-imports/{PLAN}/apply"
    )));
    assert!(
        applied
            .to_ascii_lowercase()
            .contains("idempotency-key: apply-1")
    );
    assert_eq!(
        body_of(&applied)["acknowledgements"],
        json!(["default_result_policy", "community_ratings_opt_in_only"])
    );
    assert!(request_text(&requests, 5).contains(&format!(
        "POST /api/v1/admin/dynamic-playlists/imports/{PLAN}/apply"
    )));
}

#[test]
fn l04_snapshot_build_reports_mode_cap_and_writes_a_private_complete_file() {
    let entries = format!(
        r#"{{"occurrenceId":"44444444-4444-4444-8444-444444444444","ordinal":1,"available":true,"track":{{"namespace":"melodee","instance":"server-a","id":"{TRACK}","capturedTitle":"One"}}}},{{"occurrenceId":"55555555-5555-4555-8555-555555555555","ordinal":2,"available":false,"track":{{"namespace":"melodee","instance":"server-a","id":"{TRACK}","capturedTitle":"One"}}}}"#
    );
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("snap shot 夜.json");
    let mock = serve(vec![
        Response::json(&metadata("").replace("\"revision\":2", "\"revision\":4")),
        Response::json(&format!(
            r#"{{"evaluationId":"{EVALUATION}","sourcePlaylistId":"{PLAYLIST}","revision":4,"evaluatedAtMillis":1,"expiresAtMillis":2,"mode":"explicit","appliedPolicy":{{"order":"random","maxTracks":2}},"resultCount":2,"hasMoreMatches":false,"knownDurationMillis":0,"unknownDurationCount":2,"items":[]}}"#
        ))
        .status("201 Created"),
        Response::json(&snapshot_body(&entries)),
    ]);
    let built = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "snapshot",
            PLAYLIST,
            "--out",
            out.to_str().unwrap(),
        ],
        &env(),
        &[],
    );
    assert_eq!(built.status.code(), Some(0), "{}", stderr(&built));
    let summary = json_stdout(&built);
    assert_eq!(summary["format"], "snapshot");
    assert_eq!(summary["evaluation_id"], EVALUATION);
    assert_eq!(summary["selection_mode"], "explicit");
    assert_eq!(summary["result_policy"]["maxTracks"], 2);
    assert_eq!(summary["result_count"], 2);
    let saved: Value = serde_json::from_slice(&std::fs::read(&out).unwrap()).unwrap();
    assert_eq!(saved["schema"], "melodee-playlist-snapshot/1");
    assert_eq!(saved["entries"].as_array().unwrap().len(), 2);
    assert_eq!(saved["entries"][0]["ordinal"], 1);
    assert_eq!(saved["entries"][1]["ordinal"], 2);
    assert_eq!(
        saved["entries"][0]["track"]["id"],
        saved["entries"][1]["track"]["id"]
    );
    assert_eq!(saved["entries"][1]["available"], false);
    assert!(!stderr(&built).contains(out.to_str().unwrap()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&out).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "snapshot output must be private");
    }
    let requests = mock.requests();
    assert!(
        request_text(&requests, 0).contains(&format!("GET /api/v1/playlists/{PLAYLIST}/metadata"))
    );
    assert!(
        request_text(&requests, 1)
            .contains(&format!("POST /api/v1/playlists/{PLAYLIST}/evaluations"))
    );
    assert_eq!(body_of(&request_text(&requests, 1))["revision"], 4);
    assert!(request_text(&requests, 2).contains(&format!(
        "GET /api/v1/playlist-evaluations/{EVALUATION}/snapshot"
    )));
}

#[test]
fn l05_snapshot_import_retains_namespaced_references_and_repeats() {
    let foreign = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let snapshot = json!({
        "schema": "melodee-playlist-snapshot/1",
        "kind": "static",
        "source": {
            "namespace": "remote-instance",
            "instance": "server-b",
            "id": "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
            "revision": 3
        },
        "evaluationId": EVALUATION,
        "evaluatedAtMillis": 1,
        "exportedAtMillis": 2,
        "selectionMode": "explicit",
        "resultPolicy": {"order": "title_asc", "maxTracks": 2},
        "entries": [
            {
                "occurrenceId": "cccccccc-cccc-4ccc-8ccc-cccccccccccc",
                "ordinal": 1,
                "available": true,
                "track": {
                    "namespace": "remote-instance",
                    "instance": "server-b",
                    "id": foreign,
                    "capturedTitle": "Ghost",
                    "artist": "Nobody",
                    "capturedDurationMillis": 1
                }
            },
            {
                "occurrenceId": "dddddddd-dddd-4ddd-8ddd-dddddddddddd",
                "ordinal": 2,
                "available": false,
                "track": {
                    "namespace": "remote-instance",
                    "instance": "server-b",
                    "id": foreign,
                    "capturedTitle": "Ghost",
                    "artist": "Nobody",
                    "capturedDurationMillis": 1
                }
            }
        ]
    });
    let (_dir, path) = temp_file("snapshot.json", &serde_json::to_vec(&snapshot).unwrap());
    let preview = r#"{"plan":{"id":"66666666-6666-4666-8666-666666666666","targetAccountId":"77777777-7777-4777-8777-777777777777","createdBy":"x","sourceNamespace":"remote-instance","sourceInstance":"server-b","schemaVersion":"melodee-user-state/1","contentDigest":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","status":"preview","itemCount":1,"appliedCount":0,"conflictCount":0,"unresolvedCount":2,"cursorOrdinal":0,"planRevision":7,"createdAtMillis":1},"replayed":false,"conflicts":[],"unresolved":[]}"#;
    let mock = serve(vec![
        Response::json(preview).status("201 Created"),
        Response::json(r#"{"plan":{"planRevision":7},"items":[],"nextCursor":null}"#),
        Response::json(r#"{"applied":2,"status":"applied"}"#),
    ]);
    let previewed = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "import",
            path.to_str().unwrap(),
            "--format",
            "snapshot",
            "--mode",
            "create",
            "--preview",
        ],
        &env(),
        &[],
    );
    assert_eq!(previewed.status.code(), Some(0), "{}", stderr(&previewed));
    let applied = run_with_env(
        &[
            "--server", &mock.url, "-o", "json", "playlist", "import", "--format", "snapshot",
            "--mode", "create", "--plan", PLAN, "--apply",
        ],
        &env(),
        &[],
    );
    assert_eq!(applied.status.code(), Some(0), "{}", stderr(&applied));
    let requests = mock.requests();
    let preview = request_text(&requests, 0);
    assert!(preview.contains("POST /api/v1/user-state/import/preview"));
    let body = body_of(&preview);
    let document = &body["document"];
    assert_eq!(document["schema"], "melodee-user-state/1");
    assert_eq!(document["source"]["namespace"], "remote-instance");
    assert_eq!(document["source"]["instance"], "server-b");
    let playlist = &document["playlists"][0];
    assert_eq!(playlist["kind"], "static");
    let entries = playlist["entries"].as_array().unwrap();
    assert_eq!(
        entries.len(),
        2,
        "repeated occurrences must not be collapsed"
    );
    let first = entries[0]["track"]["legacyRef"].as_str().unwrap();
    let second = entries[1]["track"]["legacyRef"].as_str().unwrap();
    assert_eq!(first, second);
    assert!(first.contains("remote-instance"));
    assert!(first.contains("server-b"));
    assert!(first.contains(foreign));
    assert_eq!(entries[0]["track"]["title"], "Ghost");
    assert!(request_text(&requests, 1).contains(&format!("GET /api/v1/user-state/imports/{PLAN}")));
    let apply = request_text(&requests, 2);
    assert!(apply.contains(&format!("POST /api/v1/user-state/imports/{PLAN}/apply")));
    assert_eq!(body_of(&apply)["planRevision"], 7);
}

#[test]
fn l06_community_sharing_is_current_account_only() {
    let mock = serve(vec![
        Response::json(r#"{"shareRatingsWithCommunity":false,"revision":3,"updatedAtMillis":1}"#),
        Response::json(r#"{"shareRatingsWithCommunity":true,"revision":4,"updatedAtMillis":2}"#),
    ]);
    let shown = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "listener",
            "community-sharing",
            "show",
        ],
        &env(),
        &[],
    );
    assert_eq!(shown.status.code(), Some(0), "{}", stderr(&shown));
    assert_eq!(json_stdout(&shown)["revision"], 3);
    let set = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "listener",
            "community-sharing",
            "set",
            "true",
            "--revision",
            "3",
        ],
        &env(),
        &[],
    );
    assert_eq!(set.status.code(), Some(0), "{}", stderr(&set));
    let requests = mock.requests();
    assert!(request_text(&requests, 0).contains("GET /api/v1/listener/community-sharing"));
    let update = request_text(&requests, 1);
    assert!(update.contains("PUT /api/v1/listener/community-sharing"));
    let body = body_of(&update);
    assert_eq!(body["shareRatingsWithCommunity"], true);
    assert_eq!(body["revision"], 3);
    assert!(
        body.get("accountId").is_none() && body.get("targetAccountId").is_none(),
        "consent writes are current-account only"
    );
    let targeting = run_with_env(
        &[
            "--server",
            "http://127.0.0.1:1",
            "listener",
            "community-sharing",
            "set",
            "true",
            "--revision",
            "0",
            "--account",
            "77777777-7777-4777-8777-777777777777",
        ],
        &env(),
        &[],
    );
    assert_eq!(targeting.status.code(), Some(2));
    let negative = run_with_env(
        &[
            "--server",
            "http://127.0.0.1:1",
            "listener",
            "community-sharing",
            "set",
            "true",
            "--revision",
            "-1",
        ],
        &env(),
        &[],
    );
    assert_eq!(negative.status.code(), Some(4));
}

#[test]
fn l07_http_and_invalid_query_results_preserve_machine_codes() {
    for (status, code, reason) in [
        ("401 Unauthorized", "unauthorized", "unauthorized"),
        ("403 Forbidden", "forbidden", "forbidden"),
        ("409 Conflict", "revision_conflict", "conflict"),
        ("410 Gone", "evaluation_expired", "gone"),
        ("429 Too Many Requests", "evaluation_limit", "limited"),
        (
            "503 Service Unavailable",
            "evaluation_timeout",
            "unavailable",
        ),
    ] {
        let mock = serve_one(
            Response::json(&format!(
                r#"{{"error":{{"code":"{code}","message":"{reason}"}}}}"#
            ))
            .status(status),
        );
        let out = run_with_env(
            &[
                "--server",
                &mock.url,
                "-o",
                "json",
                "playlist",
                "activate",
                PLAYLIST,
                "--revision",
                "1",
            ],
            &env(),
            &[],
        );
        assert_eq!(out.status.code(), Some(6), "{status}: {}", stderr(&out));
        assert!(stdout(&out).is_empty(), "errors never write stdout");
        let error: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(error["server_code"], code);
        assert_eq!(error["http_status"], status[..3].parse::<u16>().unwrap());
    }
    let mock = serve_one(
        Response::json(r#"{"error":{"code":"invalid_mql","message":"predicate is invalid"}}"#)
            .status("400 Bad Request"),
    );
    let draft = json!({
        "title": "Bad",
        "mqlQuery": "starred:true",
        "resultPolicy": {"order": "random", "maxTracks": 100}
    });
    let (_dir, path) = temp_file("bad.json", &serde_json::to_vec(&draft).unwrap());
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "preview",
            "--file",
            path.to_str().unwrap(),
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(6), "{}", stderr(&out));
    assert!(stdout(&out).is_empty());
    let error: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(error["server_code"], "invalid_mql");
}

#[test]
fn l08_l09_file_output_is_private_and_diagnostics_leak_no_credentials_or_paths() {
    let secret = "0123456789abcdef0123456789abcdef";
    let mock = serve_one(
        Response::json(r#"{"error":{"code":"forbidden","message":"scope denied"}}"#)
            .status("403 Forbidden"),
    );
    let draft = json!({
        "title": "Private draft",
        "mqlQuery": "preference.rating > 0",
        "resultPolicy": {"order": "rating_desc", "maxTracks": 100}
    });
    let (dir, path) = temp_file("私密 draft.json", &serde_json::to_vec(&draft).unwrap());
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "preview",
            "--file",
            path.to_str().unwrap(),
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(6), "{}", stderr(&out));
    let stderr_text = stderr(&out);
    assert!(!stdout(&out).contains(secret));
    assert!(!stderr_text.contains(secret));
    assert!(!stderr_text.contains("preference.rating"));
    assert!(!stderr_text.contains(path.to_str().unwrap()));
    let export = r#"{"schema":"melodee-dynamic-playlist/1","source":{"namespace":"melodee","instance":"server-a","id":"33333333-3333-4333-8333-333333333333"},"title":"Mix","kind":"dynamic","visibility":"public","isActive":true,"mqlVersion":"mql/1","mqlQuery":"preference.favorite = true","resultPolicy":{"order":"random","maxTracks":100}}"#;
    let mock = serve_one(Response::json(export));
    let out_path = dir.path().join("定義 夜.json");
    let written = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "export",
            PLAYLIST,
            "--format",
            "definition",
            "--out",
            out_path.to_str().unwrap(),
        ],
        &env(),
        &[],
    );
    assert_eq!(written.status.code(), Some(0), "{}", stderr(&written));
    let saved: Value = serde_json::from_slice(&std::fs::read(&out_path).unwrap()).unwrap();
    assert_eq!(saved["schema"], "melodee-dynamic-playlist/1");
    assert!(!stderr(&written).contains(out_path.to_str().unwrap()));
    assert!(
        !json_stdout(&written)
            .to_string()
            .contains(out_path.to_str().unwrap())
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&out_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}
