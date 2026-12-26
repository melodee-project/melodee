//! PAT authentication ergonomics and full non-admin endpoint parity tests
//! against a controlled loopback mock server.
mod common;

use common::*;
use serde_json::json;

const TOKEN: &str = "0123456789abcdef0123456789abcdef";
const ACCOUNT_ID: &str = "11111111-1111-4111-8111-111111111111";
const ARTIST_ID: &str = "22222222-2222-4222-8222-222222222222";
const RELEASE_ID: &str = "33333333-3333-4333-8333-333333333333";
const TRACK_ID: &str = "44444444-4444-4444-8444-444444444444";
const PLAYBACK_ID: &str = "55555555-5555-4555-8555-555555555555";
const CONTACT_ID: &str = "66666666-6666-4666-8666-666666666666";
const CURATION_ID: &str = "77777777-7777-4777-8777-777777777777";

fn env() -> Vec<(&'static str, &'static str)> {
    vec![("MELODEE_AUTOMATION_TOKEN", TOKEN)]
}

fn capabilities() -> Response {
    Response::json(
        r#"{"apiVersion":"v1","serverVersion":"0.0.0","authentication":["bearer"],"maxPageSize":100,"maxArtworkBytes":10485760,"rangeStreaming":true,"streamValidator":"sha256","playPolicyRevision":1,"playMinimumPlayedMs":30000,"playMinimumFractionBasisPoints":5000}"#,
    )
}

fn request_text(requests: &[Vec<u8>], index: usize) -> String {
    String::from_utf8_lossy(&requests[index]).into_owned()
}

#[cfg(unix)]
fn write_private_file(path: &std::path::Path, content: &[u8]) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, content).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
}

#[cfg(not(unix))]
fn write_private_file(path: &std::path::Path, content: &[u8]) {
    std::fs::write(path, content).unwrap();
}

#[test]
fn pat_whoami_verify_and_revoke_self_work_with_explicit_tokens() {
    let dir = tempfile::tempdir().unwrap();
    let token_path = dir.path().join("pat.token");
    write_private_file(&token_path, format!("{TOKEN}\n").as_bytes());

    let principal = json!({
        "accountId": ACCOUNT_ID,
        "displayName": "Batch Agent",
        "status": "active",
        "capabilities": ["admin_catalog"],
        "automationScopes": ["catalog.admin.read", "catalog.admin.write"],
        "authenticatedAtMillis": null,
        "avatarRevision": null
    });
    let mock = serve(vec![
        Response::json(&principal.to_string()),
        Response::json(&principal.to_string()),
        capabilities(),
        Response::json(r#"{"error":{"code":"unauthenticated","message":"revoked"}}"#)
            .status("401 Unauthorized"),
        Response::json("").status("204 No Content"),
    ]);

    // 1. `auth whoami` via `--token-file`.
    let out = run(&[
        "--server",
        &mock.url,
        "--token-file",
        token_path.to_str().unwrap(),
        "-o",
        "json",
        "auth",
        "whoami",
    ]);
    let whoami = json_stdout(&out);
    assert_eq!(whoami["accountId"], ACCOUNT_ID);
    assert_eq!(
        whoami["automationScopes"],
        json!(["catalog.admin.read", "catalog.admin.write"])
    );

    // 2. `auth status --verify` succeeds via `MELODEE_AUTOMATION_TOKEN` and surfaces principal + scopes.
    let out = run_with_env(
        &[
            "--server", &mock.url, "-o", "json", "auth", "status", "--verify",
        ],
        &env(),
        &[],
    );
    let verified = json_stdout(&out);
    assert_eq!(verified["verified"], true);
    assert_eq!(verified["account_id"], ACCOUNT_ID);
    assert_eq!(
        verified["automation_scopes"],
        json!(["catalog.admin.read", "catalog.admin.write"])
    );

    // 3. `auth status --verify` reports `verified: false` cleanly when the server rejects the token.
    let out = run_with_env(
        &[
            "--server", &mock.url, "-o", "json", "auth", "status", "--verify",
        ],
        &env(),
        &[],
    );
    let denied = json_stdout(&out);
    assert_eq!(denied["verified"], false);
    assert_eq!(denied["verification_error"]["http_status"], 401);

    // 4. `auth revoke-self --yes` calls `DELETE /api/v1/auth/automation-tokens/self`.
    let out = run(&[
        "--server",
        &mock.url,
        "--token-file",
        token_path.to_str().unwrap(),
        "-o",
        "json",
        "auth",
        "revoke-self",
        "--yes",
    ]);
    let revoked = json_stdout(&out);
    assert_eq!(revoked["revoked"], true);
    assert_eq!(revoked["self"], true);
    assert_eq!(revoked["source"], "token-file");

    let requests = mock.requests();
    assert!(request_text(&requests, 0).starts_with("GET /api/v1/auth/principal "));
    assert!(request_text(&requests, 1).starts_with("GET /api/v1/auth/principal "));
    assert!(request_text(&requests, 2).starts_with("GET /api/v1/capabilities "));
    assert!(request_text(&requests, 4).starts_with("DELETE /api/v1/auth/automation-tokens/self "));
}

#[test]
fn account_contacts_profile_settings_and_avatars_hit_published_routes() {
    let dir = tempfile::tempdir().unwrap();
    let verify_file = dir.path().join("verify.txt");
    write_private_file(&verify_file, b"verify-token-value\n");
    let avatar_upload = dir.path().join("avatar.webp");
    std::fs::write(&avatar_upload, b"RIFF....WEBP").unwrap();
    let avatar_out = dir.path().join("downloaded.webp");
    let public_avatar_out = dir.path().join("public.webp");

    let mock = serve(vec![
        Response::json("[]"),
        Response::json(r#"{"status":"accepted"}"#),
        Response::json(r#"{"verified":true}"#),
        Response::json("").status("204 No Content"),
        Response::json(
            r#"{"accountId":"11111111-1111-4111-8111-111111111111","displayName":"User"}"#,
        ),
        Response::json(r#"{"isPublic":false,"displayName":"User"}"#),
        Response::json(r#"{"isPublic":true,"displayName":"New Name","tagline":null}"#),
        capabilities(),
        Response::json(r#"{"revision":2}"#).status("201 Created"),
        Response::json("")
            .without_content_type()
            .header("Content-Type", "image/webp")
            .body(b"RIFF....WEBP"),
        Response::json("").status("204 No Content"),
        Response::json(r#"{"displayName":"Public User"}"#),
        Response::json("")
            .without_content_type()
            .header("Content-Type", "image/webp")
            .body(b"RIFF....PUB"),
    ]);

    for (args, expected_prefix) in [
        (
            vec!["auth", "contacts", "list"],
            "GET /api/v1/auth/contacts ",
        ),
        (
            vec![
                "auth",
                "contacts",
                "enroll",
                "--email",
                "a@example.com",
                "--yes",
            ],
            "POST /api/v1/auth/contacts ",
        ),
        (
            vec![
                "auth",
                "contacts",
                "verify",
                "--verification-token-file",
                verify_file.to_str().unwrap(),
            ],
            "POST /api/v1/auth/contacts/verify ",
        ),
        (
            vec!["auth", "contacts", "retire", CONTACT_ID, "--yes"],
            &format!("DELETE /api/v1/auth/contacts/{CONTACT_ID} "),
        ),
        (
            vec!["account", "profile", "--timezone", "America/Chicago"],
            "GET /api/v1/profile?timezone=America%2FChicago ",
        ),
        (
            vec!["account", "settings-show"],
            "GET /api/v1/profile/settings ",
        ),
        (
            vec![
                "account",
                "settings-update",
                "--is-public",
                "true",
                "--display-name",
                "New Name",
                "--clear-tagline",
                "--yes",
            ],
            "PATCH /api/v1/profile/settings ",
        ),
    ] {
        let mut cmd = vec!["--server", &mock.url, "-o", "json"];
        cmd.extend(args);
        let out = run_with_env(&cmd, &env(), &[]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{expected_prefix}: {}",
            stderr(&out)
        );
    }

    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "account",
            "avatar-upload",
            "--file",
            avatar_upload.to_str().unwrap(),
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
            "account",
            "avatar-show",
            "--out",
            avatar_out.to_str().unwrap(),
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(std::fs::read(&avatar_out).unwrap(), b"RIFF....WEBP");

    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "account",
            "avatar-delete",
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));

    let out = run(&[
        "--server",
        &mock.url,
        "-o",
        "json",
        "account",
        "public-profile",
        "steven",
    ]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));

    let out = run(&[
        "--server",
        &mock.url,
        "-o",
        "json",
        "account",
        "public-avatar",
        "steven",
        "--out",
        public_avatar_out.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(std::fs::read(&public_avatar_out).unwrap(), b"RIFF....PUB");

    let requests = mock.requests();
    assert!(request_text(&requests, 0).starts_with("GET /api/v1/auth/contacts "));
    assert!(request_text(&requests, 1).starts_with("POST /api/v1/auth/contacts "));
    assert!(request_text(&requests, 2).starts_with("POST /api/v1/auth/contacts/verify "));
    assert!(
        request_text(&requests, 3)
            .starts_with(&format!("DELETE /api/v1/auth/contacts/{CONTACT_ID} "))
    );
    assert!(
        request_text(&requests, 4).starts_with("GET /api/v1/profile?timezone=America%2FChicago ")
    );
    assert!(request_text(&requests, 5).starts_with("GET /api/v1/profile/settings "));
    let patch = request_text(&requests, 6);
    assert!(patch.starts_with("PATCH /api/v1/profile/settings "));
    assert!(patch.contains(r#""tagline":null"#));
    assert!(request_text(&requests, 8).starts_with("POST /api/v1/profile/avatar "));
    assert!(request_text(&requests, 9).starts_with("GET /api/v1/profile/avatar "));
    assert!(request_text(&requests, 10).starts_with("DELETE /api/v1/profile/avatar "));
    assert!(request_text(&requests, 11).starts_with("GET /api/v1/public/profiles/steven "));
    assert!(request_text(&requests, 12).starts_with("GET /api/v1/public/profiles/steven/avatar "));
}

#[test]
fn catalog_discovery_artwork_owner_charts_presence_and_entity_listener_parity_work() {
    let dir = tempfile::tempdir().unwrap();
    let owner_cover = dir.path().join("curation.webp");
    let track_file = dir.path().join("track.flac");

    let mock = serve(vec![
        Response::json(r#"{"artists":1,"releases":2,"tracks":3}"#),
        Response::json(r#"{"items":[]}"#),
        Response::json(r#"{"items":[]}"#),
        Response::json("")
            .without_content_type()
            .header("Content-Type", "audio/flac")
            .body(b"fLaC1234"),
        Response::json("")
            .without_content_type()
            .header("Content-Type", "image/webp")
            .body(b"RIFF....CUR"),
        Response::json(r#"{"items":[]}"#),
        Response::json(r#"{"slug":"top-prog","entries":[]}"#),
        Response::json("").status("204 No Content"),
        Response::json("").status("204 No Content"),
        // Artist favorite list/show/add/remove + release favorite list/show/add/remove
        capabilities(),
        Response::json(r#"{"items":[],"nextCursor":null}"#),
        capabilities(),
        Response::json(r#"{"favorite":true}"#),
        capabilities(),
        Response::json(r#"{"favorite":true}"#),
        capabilities(),
        Response::json(r#"{"favorite":false}"#),
        capabilities(),
        Response::json(r#"{"items":[],"nextCursor":null}"#),
        // Listener artist/release state, ratings, dislikes, pins + rating lists
        Response::json(r#"{"favorite":true,"rating":5,"disliked":false}"#),
        Response::json(r#"{"items":[],"nextCursor":null}"#),
        Response::json("").status("204 No Content"),
        Response::json("").status("204 No Content"),
        Response::json("").status("204 No Content"),
        Response::json("").status("204 No Content"),
        Response::json(r#"{"pinned":true}"#),
        Response::json("").status("204 No Content"),
        Response::json("").status("204 No Content"),
    ]);

    for args in [
        vec!["server", "catalog-stats"],
        vec!["artist", "relationships", ARTIST_ID],
        vec![
            "track",
            "random",
            "--limit",
            "10",
            "--favorite-only",
            "true",
            "--min-rating",
            "4",
        ],
        vec![
            "track",
            "stream",
            TRACK_ID,
            "--out",
            track_file.to_str().unwrap(),
        ],
        vec![
            "artwork",
            "owner",
            "curation",
            CURATION_ID,
            "--out",
            owner_cover.to_str().unwrap(),
        ],
        vec!["chart", "list", "--limit", "5"],
        vec!["chart", "show", "top-prog"],
        vec![
            "playback",
            "presence-set",
            "--track-id",
            TRACK_ID,
            "--playback-id",
            PLAYBACK_ID,
            "--position-ms",
            "15000",
            "--played-ms",
            "15000",
            "--state",
            "playing",
        ],
        vec!["playback", "presence-clear", "--playback-id", PLAYBACK_ID],
        vec!["favorite", "list", "--kind", "artist"],
        vec!["favorite", "show", "--kind", "artist", ARTIST_ID],
        vec!["favorite", "add", "--kind", "release", RELEASE_ID],
        vec!["favorite", "remove", "--kind", "release", RELEASE_ID],
        vec!["favorite", "list", "--kind", "release"],
        vec!["listener", "state", "--kind", "release", RELEASE_ID],
        vec![
            "listener",
            "rating",
            "list",
            "--kind",
            "artist",
            "--min-rating",
            "4",
        ],
        vec![
            "listener", "rating", "set", "--kind", "artist", ARTIST_ID, "5",
        ],
        vec![
            "listener", "rating", "clear", "--kind", "release", RELEASE_ID,
        ],
        vec!["listener", "dislike", "set", "--kind", "artist", ARTIST_ID],
        vec![
            "listener", "dislike", "clear", "--kind", "release", RELEASE_ID,
        ],
        vec!["listener", "pin", "show", "--kind", "release", RELEASE_ID],
        vec!["listener", "pin", "set", "--kind", "artist", ARTIST_ID],
        vec!["listener", "pin", "remove", TRACK_ID],
    ] {
        let mut cmd = vec!["--server", &mock.url, "-o", "json"];
        cmd.extend(args);
        let out = run_with_env(&cmd, &env(), &[]);
        assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    }

    assert_eq!(std::fs::read(&track_file).unwrap(), b"fLaC1234");
    assert_eq!(std::fs::read(&owner_cover).unwrap(), b"RIFF....CUR");

    let requests = mock.requests();
    assert!(request_text(&requests, 0).starts_with("GET /api/v1/stats/catalog "));
    assert!(
        request_text(&requests, 1)
            .starts_with(&format!("GET /api/v1/artists/{ARTIST_ID}/relationships "))
    );
    let random_req = request_text(&requests, 2);
    assert!(random_req.starts_with("GET /api/v1/tracks/random?"));
    assert!(random_req.contains("limit=10"));
    assert!(random_req.contains("favoriteOnly=true"));
    assert!(random_req.contains("minRating=4"));
    assert!(
        request_text(&requests, 3).starts_with(&format!("GET /api/v1/tracks/{TRACK_ID}/stream "))
    );
    assert!(
        request_text(&requests, 4)
            .starts_with(&format!("GET /api/v1/artworks/curation/{CURATION_ID} "))
    );
    assert!(request_text(&requests, 5).starts_with("GET /api/v1/charts?limit=5 "));
    assert!(request_text(&requests, 6).starts_with("GET /api/v1/charts/top-prog "));
    assert!(request_text(&requests, 7).starts_with("PUT /api/v1/playback/presence "));
    assert!(request_text(&requests, 8).starts_with(&format!(
        "DELETE /api/v1/playback/presence?playbackId={PLAYBACK_ID} "
    )));
    assert!(request_text(&requests, 10).starts_with("GET /api/v1/favorites/artists?limit=25 "));
    assert!(
        request_text(&requests, 12)
            .starts_with(&format!("GET /api/v1/artists/{ARTIST_ID}/favorite "))
    );
    assert!(
        request_text(&requests, 14)
            .starts_with(&format!("PUT /api/v1/releases/{RELEASE_ID}/favorite "))
    );
    assert!(
        request_text(&requests, 16)
            .starts_with(&format!("DELETE /api/v1/releases/{RELEASE_ID}/favorite "))
    );
    assert!(request_text(&requests, 18).starts_with("GET /api/v1/favorites/releases?limit=25 "));
    assert!(request_text(&requests, 19).starts_with(&format!(
        "GET /api/v1/releases/{RELEASE_ID}/listener-state "
    )));
    assert!(request_text(&requests, 20).starts_with("GET /api/v1/ratings/artists?minRating=4 "));
    assert!(
        request_text(&requests, 21)
            .starts_with(&format!("PUT /api/v1/artists/{ARTIST_ID}/rating "))
    );
    assert!(
        request_text(&requests, 22)
            .starts_with(&format!("DELETE /api/v1/releases/{RELEASE_ID}/rating "))
    );
    assert!(
        request_text(&requests, 23)
            .starts_with(&format!("PUT /api/v1/artists/{ARTIST_ID}/dislike "))
    );
    assert!(
        request_text(&requests, 24)
            .starts_with(&format!("DELETE /api/v1/releases/{RELEASE_ID}/dislike "))
    );
    assert!(
        request_text(&requests, 25).starts_with(&format!("GET /api/v1/releases/{RELEASE_ID}/pin "))
    );
    assert!(
        request_text(&requests, 26).starts_with(&format!("PUT /api/v1/artists/{ARTIST_ID}/pin "))
    );
    assert!(
        request_text(&requests, 27).starts_with(&format!("DELETE /api/v1/tracks/{TRACK_ID}/pin "))
    );
}

#[test]
fn admin_agent_catalog_inspect_alias_apply_and_curation_candidate_work_end_to_end() {
    let dir = tempfile::tempdir().unwrap();
    let plan_path = dir.path().join("alias-plan.json");
    std::fs::write(
        &plan_path,
        json!({
            "artistAliases": [
                { "artistId": ARTIST_ID, "name": "Dream Theater", "scope": "curation" },
                { "artistId": ARTIST_ID, "name": "Dream Theater US", "scope": "curation" }
            ],
            "releaseAliases": [
                { "releaseId": RELEASE_ID, "name": "Existing Variant", "scope": "curation" },
                { "releaseId": RELEASE_ID, "name": "Scenes from a Memory", "scope": "curation" }
            ]
        })
        .to_string(),
    )
    .unwrap();

    let search_resp = json!({
        "artists": [{ "id": ARTIST_ID, "name": "Dream Theater", "kind": "group", "releaseCount": 1 }],
        "releases": [],
        "tracks": []
    });
    let artist_detail_resp = json!({
        "id": ARTIST_ID,
        "name": "Dream Theater",
        "kind": "group",
        "revision": 1,
        "aliases": [{ "name": "DT", "scope": "curation" }],
        "releaseCount": 1,
        "trackCreditCount": 12,
        "releases": {
            "items": [{
                "id": RELEASE_ID,
                "title": "Metropolis Pt. 2: Scenes From A Memory",
                "mainArtistId": ARTIST_ID,
                "mainArtistName": "Dream Theater",
                "releaseKind": "real",
                "classification": "studio",
                "originalYear": 1999,
                "trackCount": 12
            }],
            "nextCursor": null
        }
    });
    let release_aliases_resp = json!({
        "items": [{ "id": "88888888-8888-4888-8888-888888888888", "name": "Existing Variant", "scope": "curation" }],
        "nextCursor": null
    });
    let curation_cards_resp = json!({ "summary": { "curationCount": 1 }, "items": [] });
    let release_detail_resp = json!({
        "id": RELEASE_ID,
        "title": "Metropolis Pt. 2: Scenes From A Memory",
        "kind": "real",
        "classification": "studio",
        "originalYear": 1999,
        "revision": 1,
        "mainArtist": {
            "id": ARTIST_ID,
            "name": "Dream Theater"
        },
        "tracks": []
    });

    let mock = serve(vec![
        // 1. admin catalog artist inspect "Dream Theater" --include-curation-cards
        Response::json(&search_resp.to_string()),
        Response::json(&artist_detail_resp.to_string()),
        Response::json(&release_aliases_resp.to_string()),
        Response::json(&curation_cards_resp.to_string()),
        // 2. admin catalog alias-apply --file plan.json --dry-run
        Response::json(&artist_detail_resp.to_string()),
        Response::json(&release_detail_resp.to_string()),
        Response::json(&release_aliases_resp.to_string()),
        // 3. admin catalog alias-apply --file plan.json --yes (handles 409 already_exists + 200 created)
        Response::json(&artist_detail_resp.to_string()),
        Response::json(&release_detail_resp.to_string()),
        Response::json(&release_aliases_resp.to_string()),
        Response {
            status: "409 Conflict",
            headers: vec![("Content-Type", "application/json".to_owned())],
            body: br#"{"code":"duplicate_alias","message":"alias already exists"}"#.to_vec(),
            delay: None,
        },
        Response::json(
            r#"{"id":"99999999-9999-4999-8999-999999999999","name":"Scenes from a Memory","scope":"curation"}"#,
        ),
        // 4. admin catalog artist alias --if-missing on 409
        Response {
            status: "409 Conflict",
            headers: vec![("Content-Type", "application/json".to_owned())],
            body: br#"{"code":"duplicate_alias","message":"alias already exists"}"#.to_vec(),
            delay: None,
        },
        // 5. admin curation confirm-candidate --release-id ... --yes
        Response::json(r#"{"status":"confirmed"}"#),
    ]);

    // 1. Inspect
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "catalog",
            "artist",
            "inspect",
            "Dream Theater",
            "--include-curation-cards",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let inspect_json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(inspect_json["artist"]["name"], "Dream Theater");
    assert_eq!(inspect_json["returnedReleases"], 1);
    assert_eq!(
        inspect_json["releases"][0]["aliases"][0]["name"],
        "Existing Variant"
    );
    assert_eq!(inspect_json["curationCards"]["summary"]["curationCount"], 1);

    // 2. alias-apply --dry-run
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "catalog",
            "alias-apply",
            "--file",
            plan_path.to_str().unwrap(),
            "--dry-run",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let dry_json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(dry_json["dryRun"], true);
    assert_eq!(dry_json["summary"]["toCreate"], 2);
    assert_eq!(dry_json["summary"]["toSkip"], 2);

    // 3. alias-apply --yes
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "catalog",
            "alias-apply",
            "--file",
            plan_path.to_str().unwrap(),
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let apply_json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(apply_json["summary"]["alreadyExists"], 1);
    assert_eq!(apply_json["summary"]["created"], 1);
    assert_eq!(apply_json["summary"]["skipped"], 2);

    // 4. artist alias --if-missing
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "catalog",
            "artist",
            "alias",
            ARTIST_ID,
            "--name",
            "DT",
            "--scope",
            "curation",
            "--if-missing",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let alias_json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(alias_json["status"], "already_exists");

    // 5. curation confirm-candidate --release-id --yes
    let out = run_with_env(
        &[
            "--server",
            &mock.url,
            "-o",
            "json",
            "admin",
            "curation",
            "confirm-candidate",
            CURATION_ID,
            "--release-id",
            RELEASE_ID,
            "--yes",
        ],
        &env(),
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let confirm_json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(confirm_json["status"], "confirmed");

    let requests = mock.requests();
    let search_req = request_text(&requests, 0);
    assert!(search_req.starts_with("GET /api/v1/search?"));
    assert!(search_req.contains("type=artists"));
    assert!(request_text(&requests, 3).starts_with(&format!(
        "GET /api/v1/admin/artists/{ARTIST_ID}/curations?limit=100 "
    )));
}
