//! Fast listener-state (C5) command/transport tests against a controlled
//! loopback server. These prove paths, bodies, bounds and non-mutation of
//! previews; real-server qualification lives in the disposable live harness.
mod common;

use common::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const TRACK: &str = "11111111-1111-4111-8111-111111111111";
const PLAYLIST: &str = "33333333-3333-4333-8333-333333333333";
const GENRE: &str = "55555555-5555-4555-8555-555555555555";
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

#[test]
fn mql_uses_the_server_registry_validation_and_execution_only() {
    let mock = serve(vec![
        Response::json(
            r#"{"version":"mql/1","fields":[{"name":"track.title","kind":"string","nullable":false,"description":"title"}]}"#,
        ),
        Response::json(
            r#"{"valid":false,"version":"mql/1","nodeCount":1,"errors":[{"code":"type_mismatch","message":"bad","start":1,"end":2}]}"#,
        ),
        Response::json(
            r#"{"version":"mql/1","items":[{"id":"11111111-1111-4111-8111-111111111111","title":"One","favorite":false}],"nextCursor":null}"#,
        ),
    ]);
    let fields = run_with_env(
        &["--server", &mock.url, "-o", "json", "mql", "fields"],
        &env(),
        &[],
    );
    assert_eq!(fields.status.code(), Some(0), "{}", stderr(&fields));
    assert_eq!(json_stdout(&fields)["version"], "mql/1");

    let invalid = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "mql",
            "validate",
            "artist.name = 5",
        ],
        &env(),
        &[],
    );
    assert_eq!(invalid.status.code(), Some(0), "{}", stderr(&invalid));
    assert_eq!(json_stdout(&invalid)["valid"], false);

    let executed = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "mql",
            "execute",
            "track.title contains 'One'",
            "--limit",
            "10",
        ],
        &env(),
        &[],
    );
    assert_eq!(executed.status.code(), Some(0), "{}", stderr(&executed));
    assert_eq!(json_stdout(&executed)["items"][0]["title"], "One");
    let requests = mock.requests();
    assert!(request_text(&requests, 0).contains("GET /api/v1/mql/fields"));
    let validate = request_text(&requests, 1);
    assert!(validate.contains("POST /api/v1/mql/validate"));
    assert_eq!(body_of(&validate)["query"], "artist.name = 5");
    let execute = request_text(&requests, 2);
    assert!(execute.contains("POST /api/v1/mql/execute"));
    assert_eq!(body_of(&execute)["limit"], 10);
}

#[test]
fn mql_validation_is_bounded_locally_and_can_fail_the_exit_status() {
    let too_long = "a".repeat(2_001);
    let out = run_with_env(
        &[
            "--server",
            "http://127.0.0.1:1",
            "-o",
            "json",
            "mql",
            "validate",
            &too_long,
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(4));
    assert!(stderr(&out).contains("2000"));

    let mock = serve_one(Response::json(
        r#"{"valid":false,"version":"mql/1","errors":[{"code":"syntax","message":"bad","start":0,"end":1}]}"#,
    ));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "mql",
            "validate",
            "track.title =",
            "--fail-on-invalid",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(4));
    let value: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["valid"], false);
}

#[test]
fn playlist_creation_occurrences_and_revision_conflict_bodies_are_published_shapes() {
    let mock = serve(vec![
        Response::json(r#"{"id":"33333333-3333-4333-8333-333333333333","ownerId":"77777777-7777-4777-8777-777777777777","title":"Live","kind":"concert","visibility":"private","revision":1,"entryCount":0,"updatedAtMillis":1,"owned":true}"#)
            .status("201 Created"),
        Response::json(r#"{"entryId":"44444444-4444-4444-8444-444444444444","revision":2}"#)
            .status("201 Created"),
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
            "--concert-artist",
            "88888888-8888-4888-8888-888888888888",
            "--concert-date",
            "2026-12-31",
        ],
        &env(),
        &[],
    );
    assert_eq!(created.status.code(), Some(0), "{}", stderr(&created));
    assert_eq!(json_stdout(&created)["kind"], "concert");

    let added = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "add-entry",
            PLAYLIST,
            "--track",
            TRACK,
            "--revision",
            "1",
            "--position",
            "1",
            "--section",
            "encore",
        ],
        &env(),
        &[],
    );
    assert_eq!(added.status.code(), Some(0), "{}", stderr(&added));
    let requests = mock.requests();
    let create = body_of(&request_text(&requests, 0));
    assert_eq!(create["kind"], "concert");
    assert_eq!(create["concert"]["date"], "2026-12-31");
    let add = request_text(&requests, 1);
    assert!(add.contains(&format!("/api/v1/playlists/{PLAYLIST}/entries")));
    let body = body_of(&add);
    assert_eq!(body["trackId"], TRACK);
    assert_eq!(body["revision"], 1);
    assert_eq!(body["section"], "encore");
}

#[test]
fn playlist_delete_requires_explicit_intent_before_any_request() {
    let out = run_with_env(
        &[
            "--server",
            "http://127.0.0.1:1",
            "-o",
            "json",
            "playlist",
            "delete",
            PLAYLIST,
            "--revision",
            "3",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(4));
    assert!(stderr(&out).contains("CONFIRMATION_REQUIRED"));
}

#[test]
fn playlist_import_preserves_repeated_tracks_and_requires_an_idempotency_key() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("playlist.json");
    std::fs::write(
        &path,
        serde_json::to_vec(&json!({
            "schema":"melodee-playlist/1",
            "title":"Repeats",
            "kind":"static",
            "visibility":"private",
            "entries":[
                {"trackId":TRACK,"section":"opening"},
                {"trackId":TRACK,"section":"encore"}
            ]
        }))
        .unwrap(),
    )
    .unwrap();
    let mock = serve_one(
        Response::json(r#"{"playlistId":"33333333-3333-4333-8333-333333333333","revision":1,"entriesWritten":2,"replayed":false}"#)
            .status("201 Created"),
    );
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "import",
            path.to_str().unwrap(),
            "--mode",
            "create",
            "--idempotency-key",
            "import-1",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let requests = mock.requests();
    let body = body_of(&request_text(&requests, 0));
    let entries = body["entries"].as_array().unwrap();
    assert_eq!(
        entries.len(),
        2,
        "repeated occurrences must not be deduplicated"
    );
    assert_eq!(entries[0]["trackId"], entries[1]["trackId"]);
    assert_eq!(body["idempotencyKey"], "import-1");
    assert_eq!(body["playlist"]["title"], "Repeats");

    let out = run_with_env(
        &[
            "--server",
            "http://127.0.0.1:1",
            "playlist",
            "import",
            path.to_str().unwrap(),
            "--mode",
            "create",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn definition_export_and_evaluated_snapshot_use_distinct_operations() {
    let evaluation = "99999999-9999-4999-8999-999999999999";
    let mock = serve(vec![
        Response::json(
            r#"{"schema":"melodee-dynamic-playlist/1","source":{"namespace":"melodee","instance":"server-a","id":"33333333-3333-4333-8333-333333333333"},"title":"Mix","kind":"dynamic","visibility":"private","isActive":true,"mqlVersion":"mql/1","mqlQuery":"genre.name = 'Rock'","resultPolicy":{"order":"random","maxTracks":100}}"#,
        ),
        Response::json(&format!(
            r#"{{"schema":"melodee-playlist-snapshot/1","kind":"static","source":{{"namespace":"melodee","instance":"server-a","id":"{PLAYLIST}","revision":4}},"evaluationId":"{evaluation}","evaluatedAtMillis":1,"exportedAtMillis":2,"selectionMode":"explicit","resultPolicy":{{"order":"random","maxTracks":2}},"entries":[{{"occurrenceId":"44444444-4444-4444-8444-444444444444","ordinal":1,"available":true,"track":{{"namespace":"melodee","instance":"server-a","id":"{TRACK}","capturedTitle":"One"}}}},{{"occurrenceId":"55555555-5555-4555-8555-555555555555","ordinal":2,"available":false,"track":{{"namespace":"melodee","instance":"server-a","id":"{TRACK}","capturedTitle":"One"}}}}]}}"#
        )),
    ]);
    let exported = run_with_env(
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
            "--revision",
            "4",
        ],
        &env(),
        &[],
    );
    assert_eq!(exported.status.code(), Some(0), "{}", stderr(&exported));
    assert_eq!(
        json_stdout(&exported)["schema"],
        "melodee-dynamic-playlist/1"
    );
    let snapshot = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "snapshot",
            PLAYLIST,
            "--evaluation",
            evaluation,
        ],
        &env(),
        &[],
    );
    assert_eq!(snapshot.status.code(), Some(0), "{}", stderr(&snapshot));
    let value = json_stdout(&snapshot);
    assert_eq!(value["schema"], "melodee-playlist-snapshot/1");
    assert_eq!(value["entries"].as_array().unwrap().len(), 2);
    assert_eq!(
        value["entries"][0]["track"]["id"],
        value["entries"][1]["track"]["id"]
    );
    let requests = mock.requests();
    assert!(request_text(&requests, 0).contains(&format!(
        "GET /api/v1/playlists/{PLAYLIST}/definition?revision=4"
    )));
    assert!(request_text(&requests, 1).contains(&format!(
        "GET /api/v1/playlist-evaluations/{evaluation}/snapshot"
    )));
    assert!(
        !request_text(&requests, 0).contains(&format!("GET /api/v1/playlists/{PLAYLIST}/export"))
    );
}

#[test]
fn listener_facts_stay_separate_and_preferences_preserve_unrelated_fields() {
    let mock = serve(vec![
        Response::json(r#"{"favorite":true,"rating":5,"disliked":true}"#),
        Response::json(
            r#"{"autoplayEnabled":true,"preferLossless":false,"scrobbleEnabled":true,"excludedGenreIds":["55555555-5555-4555-8555-555555555555"]}"#,
        ),
        Response::json(
            r#"{"autoplayEnabled":true,"preferLossless":false,"scrobbleEnabled":true,"excludedGenreIds":["55555555-5555-4555-8555-555555555555"]}"#,
        ),
    ]);
    let state = run_with_env(
        &[
            "--server", &mock.url, "-o", "json", "listener", "state", TRACK,
        ],
        &env(),
        &[],
    );
    assert_eq!(state.status.code(), Some(0), "{}", stderr(&state));
    assert_eq!(json_stdout(&state)["favorite"], true);
    assert_eq!(json_stdout(&state)["rating"], 5);
    assert_eq!(json_stdout(&state)["disliked"], true);

    let changed = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "listener",
            "preferences",
            "exclude-genre",
            GENRE,
        ],
        &env(),
        &[],
    );
    assert_eq!(changed.status.code(), Some(0), "{}", stderr(&changed));
    let requests = mock.requests();
    assert!(request_text(&requests, 0).contains("GET /api/v1/tracks/"));
    let update = request_text(&requests, 2);
    assert!(update.contains("PUT /api/v1/auth/preferences"));
    let body = body_of(&update);
    assert_eq!(body["autoplayEnabled"], true);
    assert_eq!(body["scrobbleEnabled"], true);
    assert_eq!(body["excludedGenreIds"], json!([GENRE]));
}

#[test]
fn rating_and_dislike_bounds_and_autoplay_selection_are_validated() {
    let out = run_with_env(
        &[
            "--server",
            "http://127.0.0.1:1",
            "-o",
            "json",
            "listener",
            "rating",
            "set",
            TRACK,
            "6",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(4));
    assert!(stderr(&out).contains("1 and 5"));

    let mock = serve_one(Response::json(
        r#"{"items":[{"id":"11111111-1111-4111-8111-111111111111","title":"One","favorite":false}],"policy":{"enabled":true,"excludedGenres":0,"excludesDisliked":true,"affectsExplicitPlayback":false}}"#,
    ));
    let out = run_with_env(
        &[
            "--server", &mock.url, "-o", "json", "playback", "autoplay", "--limit", "5", "--seed",
            "abc",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let requests = mock.requests();
    let request = request_text(&requests, 0);
    assert!(request.contains("GET /api/v1/playback/autoplay?limit=5&seed=abc"));
    assert_eq!(
        json_stdout(&out)["policy"]["affectsExplicitPlayback"],
        false
    );
}

#[test]
fn history_and_statistics_use_bounded_ranges_and_timezone_filters() {
    let mock = serve(vec![
        Response::json(r#"{"items":[],"nextCursor":null}"#),
        Response::json(
            r#"{"fromMillis":0,"toMillis":1000,"timezone":"America/Chicago","totals":{"plays":0,"playedMillis":0,"distinctTracks":0,"distinctArtists":0,"distinctReleases":0},"days":[],"topTracks":[],"topArtists":[],"topReleases":[]}"#,
        ),
    ]);
    let history = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "history",
            "list",
            "--from-millis",
            "10",
            "--to-millis",
            "20",
            "--limit",
            "5",
        ],
        &env(),
        &[],
    );
    assert_eq!(history.status.code(), Some(0), "{}", stderr(&history));
    let stats = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "history",
            "stats",
            "--timezone",
            "America/Chicago",
        ],
        &env(),
        &[],
    );
    assert_eq!(stats.status.code(), Some(0), "{}", stderr(&stats));
    let requests = mock.requests();
    let first = request_text(&requests, 0);
    assert!(first.contains("GET /api/v1/history?fromMillis=10&toMillis=20&limit=5"));
    let second = request_text(&requests, 1);
    assert!(second.contains("GET /api/v1/stats/listening?timezone=America%2FChicago"));

    let invalid = run_with_env(
        &[
            "--server",
            "http://127.0.0.1:1",
            "-o",
            "json",
            "history",
            "list",
            "--from-millis",
            "20",
            "--to-millis",
            "10",
        ],
        &env(),
        &[],
    );
    assert_eq!(invalid.status.code(), Some(4));
}

fn canonical_document() -> Value {
    // Track references serialize all five published fields, including nulls.
    serde_json::from_str(CANONICAL_DOCUMENT).expect("canonical fixture")
}

const CANONICAL_DOCUMENT: &str = concat!(
    r#"{"schema":"melodee-user-state/1","source":{"namespace":"legacy-cli","instance":"instance-1","exportedAtMillis":1},"#,
    r#""favorites":[{"track":{"trackId":"11111111-1111-4111-8111-111111111111","legacyRef":null,"title":null,"artist":null,"durationMs":null},"favoritedAtMillis":2}],"#,
    r#""ratings":[{"track":{"trackId":"11111111-1111-4111-8111-111111111111","legacyRef":null,"title":null,"artist":null,"durationMs":null},"rating":5,"ratedAtMillis":3}],"#,
    r#""dislikes":[],"history":{"events":[],"summaries":[]},"playlists":[],"preferences":null}"#,
);

#[test]
fn user_state_inspection_recomputes_the_canonical_digest_and_fails_on_tampering() {
    let dir = tempfile::tempdir().unwrap();
    let document = canonical_document();
    let bytes = CANONICAL_DOCUMENT.as_bytes().to_vec();
    let digest = format!("{:x}", Sha256::digest(&bytes));
    let path = dir.path().join("state.json");
    std::fs::write(
        &path,
        serde_json::to_vec(&json!({"document":document,"digest":digest})).unwrap(),
    )
    .unwrap();
    let out = run(&["-o", "json", "state", "inspect", path.to_str().unwrap()]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stdout={} stderr={}",
        stdout(&out),
        stderr(&out)
    );
    let value = json_stdout(&out);
    assert_eq!(value["digest_verified"], true);
    assert_eq!(value["favorites"], 1);

    let mut tampered = canonical_document();
    tampered["favorites"][0]["favoritedAtMillis"] = json!(99);
    let tampered_bytes = serde_json::to_vec(&tampered).unwrap();
    std::fs::write(
        &path,
        serde_json::to_vec(
            &json!({"document":tampered,"digest":digest,"tampered_bytes":tampered_bytes.len()}),
        )
        .unwrap(),
    )
    .unwrap();
    let out = run(&["-o", "json", "state", "inspect", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(4));
    let value: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["digest_verified"], false);
}

#[test]
fn user_state_inspection_counts_artist_and_release_arrays() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    std::fs::write(
        &path,
        serde_json::to_vec(&json!({
            "schema": "melodee-user-state/1",
            "source": {
                "namespace": "legacy-entity",
                "instance": "instance-1",
                "exportedAtMillis": 1
            },
            "artistFavorites": [{
                "artist": { "legacyRef": "artist-1", "name": "Artist" },
                "favoritedAtMillis": 1
            }],
            "artistRatings": [{
                "artist": { "legacyRef": "artist-1" },
                "rating": 4
            }],
            "releaseFavorites": [{
                "release": {
                    "legacyRef": "release-1",
                    "title": "Release",
                    "artist": "Artist"
                }
            }],
            "releaseRatings": [{
                "release": { "legacyRef": "release-1" },
                "rating": 5
            }],
            "artistDislikes": [{
                "artist": { "legacyRef": "artist-1" }
            }],
            "releaseDislikes": [{
                "release": { "legacyRef": "release-1" }
            }],
            "trackPins": [{
                "track": { "legacyRef": "track-1" },
                "sortOrder": 2
            }],
            "artistPins": [{
                "artist": { "legacyRef": "artist-1" },
                "sortOrder": 1
            }],
            "releasePins": [{
                "release": { "legacyRef": "release-1" },
                "sortOrder": 3
            }]
        }))
        .unwrap(),
    )
    .unwrap();
    let out = run(&["-o", "json", "state", "inspect", path.to_str().unwrap()]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stdout={} stderr={}",
        stdout(&out),
        stderr(&out)
    );
    let value = json_stdout(&out);
    assert_eq!(value["artist_favorites"], 1);
    assert_eq!(value["artist_ratings"], 1);
    assert_eq!(value["release_favorites"], 1);
    assert_eq!(value["release_ratings"], 1);
    assert_eq!(value["artist_dislikes"], 1);
    assert_eq!(value["release_dislikes"], 1);
    assert_eq!(value["track_pins"], 1);
    assert_eq!(value["artist_pins"], 1);
    assert_eq!(value["release_pins"], 1);
    assert_eq!(value["valid"], true);
}

#[test]
fn user_state_preview_is_non_mutating_and_apply_requires_explicit_intent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    std::fs::write(&path, serde_json::to_vec(&canonical_document()).unwrap()).unwrap();
    let mock = serve_one(
        Response::json(
            r#"{"plan":{"id":"66666666-6666-4666-8666-666666666666","targetAccountId":"77777777-7777-4777-8777-777777777777","createdBy":"x","sourceNamespace":"legacy-cli","sourceInstance":"instance-1","schemaVersion":"melodee-user-state/1","contentDigest":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","status":"preview","itemCount":2,"appliedCount":0,"conflictCount":0,"unresolvedCount":0,"cursorOrdinal":0,"planRevision":1,"createdAtMillis":1},"replayed":false,"conflicts":[],"unresolved":[]}"#,
        )
        .status("201 Created"),
    );
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "state",
            "preview",
            path.to_str().unwrap(),
            "--mapping",
            "legacy-1=11111111-1111-4111-8111-111111111111",
            "--idempotency-key",
            "preview-1",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let requests = mock.requests();
    let request = request_text(&requests, 0);
    assert!(request.contains("POST /api/v1/user-state/import/preview"));
    let body = body_of(&request);
    assert_eq!(body["document"]["schema"], "melodee-user-state/1");
    assert_eq!(body["mappings"][0]["legacyRef"], "legacy-1");
    assert_eq!(body["idempotencyKey"], "preview-1");
    assert!(body.get("digest").is_none());

    let apply = run_with_env(
        &[
            "--server",
            "http://127.0.0.1:1",
            "-o",
            "json",
            "state",
            "apply",
            PLAN,
            "--revision",
            "1",
        ],
        &env(),
        &[],
    );
    assert_eq!(apply.status.code(), Some(4));
    assert!(stderr(&apply).contains("CONFIRMATION_REQUIRED"));
}

#[test]
fn share_creation_never_prints_the_token_and_recipient_view_is_unauthenticated() {
    let dir = tempfile::tempdir().unwrap();
    let out_path = dir.path().join("share.json");
    let mock = serve_one(
        Response::json(r#"{"id":"88888888-8888-4888-8888-888888888888","token":"deadbeefdeadbeefdeadbeefdeadbeef","sharePath":"/api/v1/public/shares/deadbeef","expiresAtMillis":1000}"#)
            .status("201 Created"),
    );
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "share",
            "create",
            "--target-kind",
            "playlist",
            "--target-id",
            PLAYLIST,
            "--out",
            out_path.to_str().unwrap(),
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(
        !stdout(&out).contains("deadbeef"),
        "stdout leaked the token: {}",
        stdout(&out)
    );
    let saved: Value = serde_json::from_slice(&std::fs::read(&out_path).unwrap()).unwrap();
    assert_eq!(saved["token"], "deadbeefdeadbeefdeadbeefdeadbeef");

    let token_file = dir.path().join("token");
    std::fs::write(&token_file, "deadbeefdeadbeefdeadbeefdeadbeef").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&token_file, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let mock = serve_one(Response::json(
        r#"{"kind":"playlist","title":"Mix","expiresAtMillis":1,"items":[]}"#,
    ));
    let out = run(&[
        "--server",
        &mock.url,
        "-o",
        "json",
        "share",
        "view",
        "--token-file",
        token_file.to_str().unwrap(),
        "--cursor",
        "0:entry-1",
    ]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let requests = mock.requests();
    let request = request_text(&requests, 0);
    assert!(request.contains("GET /api/v1/public/shares/deadbeefdeadbeefdeadbeefdeadbeef"));
    assert!(
        request.contains("cursor=0%3Aentry-1"),
        "opaque cursor not forwarded: {request}"
    );
    assert!(!request.to_ascii_lowercase().contains("authorization:"));
}

#[test]
fn notification_subscriptions_replace_only_the_named_channel() {
    let mock = serve(vec![
        Response::json(
            r#"{"items":[{"channel":"in_app","minimumSeverity":"info","enabled":true}]}"#,
        ),
        Response::json(
            r#"{"items":[{"channel":"in_app","minimumSeverity":"info","enabled":true},{"channel":"email","minimumSeverity":"critical","enabled":true,"eventKinds":["job.failure"]}]}"#,
        ),
    ]);
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "notification",
            "subscribe",
            "--channel",
            "email",
            "--minimum-severity",
            "critical",
            "--event-kind",
            "job.failure",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let requests = mock.requests();
    let update = request_text(&requests, 1);
    assert!(update.contains("PUT /api/v1/auth/notification-subscriptions"));
    let body = body_of(&update);
    assert_eq!(body["items"].as_array().unwrap().len(), 2);
    assert_eq!(body["items"][1]["channel"], "email");
}

#[test]
fn account_security_and_admin_inventory_commands_use_published_paths() {
    let mock = serve(vec![
        Response::json(
            r#"[{"id":"99999999-9999-4999-8999-999999999999","method":"magic_link","issuedAtMillis":1,"rotateAtMillis":2,"absoluteExpiryMillis":3,"current":true}]"#,
        ),
        Response::json(r#"{"items":[],"nextCursor":null}"#),
        Response::json(r#"{"items":[],"nextCursor":null}"#),
        Response::json(r#"{"items":[],"nextCursor":null}"#),
        Response::json(r#"{"revoked":3}"#),
        Response::json(
            r#"{"id":"77777777-7777-4777-8777-777777777777","displayName":"Owner","status":"active","createdAtMillis":1,"activeSessions":0,"verifiedContacts":0,"passkeys":0,"capabilities":[]}"#,
        ),
        Response {
            status: "200 OK",
            headers: vec![("Content-Type", "text/plain; version=0.0.4".to_owned())],
            body: b"# HELP melodee_up 1\nmelodee_up 1\n".to_vec(),
            delay: None,
        },
    ]);
    let sessions = run_with_env(
        &[
            "--server", &mock.url, "-o", "json", "auth", "sessions", "list",
        ],
        &env(),
        &[],
    );
    assert_eq!(sessions.status.code(), Some(0), "{}", stderr(&sessions));
    let jobs = run_with_env(
        &[
            "--server", &mock.url, "-o", "json", "admin", "jobs", "list", "--state", "failed",
        ],
        &env(),
        &[],
    );
    assert_eq!(jobs.status.code(), Some(0), "{}", stderr(&jobs));
    let assets = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "storage",
            "assets",
            "--preferred",
        ],
        &env(),
        &[],
    );
    assert_eq!(assets.status.code(), Some(0), "{}", stderr(&assets));
    let inbound = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "storage",
            "inbound",
            "--volume",
            "77777777-7777-4777-8777-777777777777",
        ],
        &env(),
        &[],
    );
    assert_eq!(inbound.status.code(), Some(0), "{}", stderr(&inbound));
    let revoked = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "accounts",
            "revoke-sessions",
            "77777777-7777-4777-8777-777777777777",
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(revoked.status.code(), Some(0), "{}", stderr(&revoked));
    let account = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "accounts",
            "show",
            "77777777-7777-4777-8777-777777777777",
        ],
        &env(),
        &[],
    );
    assert_eq!(account.status.code(), Some(0), "{}", stderr(&account));
    let metrics = run_with_env(&["--server", &mock.url, "admin", "metrics"], &env(), &[]);
    assert_eq!(metrics.status.code(), Some(0), "{}", stderr(&metrics));
    assert!(stdout(&metrics).contains("melodee_up 1"));
    let requests = mock.requests();
    assert!(request_text(&requests, 0).contains("GET /api/v1/auth/sessions"));
    assert!(request_text(&requests, 1).contains("GET /api/v1/admin/jobs?state=failed"));
    assert!(request_text(&requests, 2).contains("GET /api/v1/admin/storage/assets?preferred=true"));
    assert!(
        request_text(&requests, 3).contains(
            "GET /api/v1/admin/storage/inbound?volume=77777777-7777-4777-8777-777777777777"
        )
    );
    assert!(
        request_text(&requests, 4).contains(
            "DELETE /api/v1/admin/accounts/77777777-7777-4777-8777-777777777777/sessions"
        )
    );
    assert!(
        request_text(&requests, 5)
            .contains("GET /api/v1/admin/accounts/77777777-7777-4777-8777-777777777777")
    );
    assert!(request_text(&requests, 6).contains("GET /api/v1/admin/metrics"));
}

#[test]
fn public_share_stream_and_playlist_export_write_without_buffering_to_stdout() {
    let dir = tempfile::tempdir().unwrap();
    let token_file = dir.path().join("token");
    std::fs::write(&token_file, "deadbeefdeadbeefdeadbeefdeadbeef").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&token_file, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let stream_path = dir.path().join("shared.mp3");
    let mock = serve_one(Response {
        status: "200 OK",
        headers: vec![("Content-Type", "audio/mpeg".to_owned())],
        body: b"ID3\x04\x00\x00\x00\x00\x00\x00".to_vec(),
        delay: None,
    });
    let out = run(&[
        "--server",
        &mock.url,
        "share",
        "stream",
        "--token-file",
        token_file.to_str().unwrap(),
        "--track",
        TRACK,
        "--out",
        stream_path.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        std::fs::read(&stream_path).unwrap(),
        b"ID3\x04\x00\x00\x00\x00\x00\x00"
    );
    assert!(stdout(&out).is_empty());
    let requests = mock.requests();
    let request = request_text(&requests, 0);
    assert!(
        request.contains(&format!(
            "GET /api/v1/public/shares/deadbeefdeadbeefdeadbeefdeadbeef/tracks/{TRACK}/stream"
        )),
        "request was: {request}"
    );
    assert!(!request.to_ascii_lowercase().contains("authorization:"));

    let export_path = dir.path().join("playlist.json");
    let mock = serve_one(Response::json(
        r#"{"schema":"melodee-playlist/1","playlistId":"33333333-3333-4333-8333-333333333333","revision":1,"title":"Mix","kind":"static","visibility":"private","exportedAtMillis":1,"entries":[]}"#,
    ));
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "export",
            PLAYLIST,
            "--out",
            export_path.to_str().unwrap(),
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(stdout(&out).is_empty());
    let saved: Value = serde_json::from_slice(&std::fs::read(&export_path).unwrap()).unwrap();
    assert_eq!(saved["schema"], "melodee-playlist/1");
}

#[test]
fn user_state_plan_and_apply_job_paths_are_typed() {
    let mock = serve(vec![
        Response::json(r#"{"items":[]}"#),
        Response::json(
            r#"{"plan":{"id":"66666666-6666-4666-8666-666666666666","targetAccountId":"77777777-7777-4777-8777-777777777777","createdBy":"x","sourceNamespace":"s","sourceInstance":"i","schemaVersion":"melodee-user-state/1","contentDigest":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","status":"preview","itemCount":1,"appliedCount":0,"conflictCount":0,"unresolvedCount":0,"cursorOrdinal":0,"planRevision":1,"createdAtMillis":1},"items":[],"nextCursor":null}"#,
        ),
        Response::json(r#"{"jobId":"88888888-8888-4888-8888-888888888888"}"#)
            .status("202 Accepted"),
    ]);
    let plans = run_with_env(
        &["--server", &mock.url, "-o", "json", "state", "plans"],
        &env(),
        &[],
    );
    assert_eq!(plans.status.code(), Some(0), "{}", stderr(&plans));
    let plan = run_with_env(
        &["--server", &mock.url, "-o", "json", "state", "plan", PLAN],
        &env(),
        &[],
    );
    assert_eq!(plan.status.code(), Some(0), "{}", stderr(&plan));
    let job = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "state",
            "apply-job",
            PLAN,
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(job.status.code(), Some(0), "{}", stderr(&job));
    let requests = mock.requests();
    assert!(request_text(&requests, 0).contains("GET /api/v1/user-state/imports"));
    assert!(request_text(&requests, 1).contains(&format!("GET /api/v1/user-state/imports/{PLAN}")));
    assert!(
        request_text(&requests, 2)
            .contains(&format!("POST /api/v1/user-state/imports/{PLAN}/apply-job"))
    );
}

#[test]
fn bootstrap_requires_a_private_64_hex_code_before_any_request() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bootstrap-code");
    std::fs::write(&path, "not-a-code").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let out = run_with_env(
        &[
            "--server",
            "http://127.0.0.1:1",
            "auth",
            "bootstrap",
            "--code-file",
            path.to_str().unwrap(),
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(4));
    assert!(stderr(&out).contains("64-hex"));
}

#[test]
fn playlist_update_edits_saved_mql_and_remove_closes_an_occurrence() {
    let mock = serve(vec![
        Response::json(
            r#"{"id":"33333333-3333-4333-8333-333333333333","ownerId":"77777777-7777-4777-8777-777777777777","title":"Renamed","kind":"dynamic","visibility":"public","mqlQuery":"genre.name = 'Jazz'","revision":3,"entryCount":0,"updatedAtMillis":1,"owned":true}"#,
        ),
        Response::json(r#"{"revision":4}"#),
    ]);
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
            "--title",
            "Renamed",
            "--visibility",
            "public",
            "--mql",
            "genre.name = 'Jazz'",
        ],
        &env(),
        &[],
    );
    assert_eq!(updated.status.code(), Some(0), "{}", stderr(&updated));
    let removed = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "playlist",
            "remove-entry",
            PLAYLIST,
            "44444444-4444-4444-8444-444444444444",
            "--revision",
            "3",
        ],
        &env(),
        &[],
    );
    assert_eq!(removed.status.code(), Some(0), "{}", stderr(&removed));
    assert_eq!(json_stdout(&removed)["revision"], 4);
    let requests = mock.requests();
    let update = request_text(&requests, 0);
    assert!(update.contains(&format!("PUT /api/v1/playlists/{PLAYLIST}")));
    let body = body_of(&update);
    assert_eq!(body["revision"], 2);
    assert_eq!(body["mqlQuery"], "genre.name = 'Jazz'");
    assert_eq!(body["visibility"], "public");
    let remove = request_text(&requests, 1);
    assert!(remove.contains(&format!(
        "DELETE /api/v1/playlists/{PLAYLIST}/entries/44444444-4444-4444-8444-444444444444?revision=3"
    )));
}
