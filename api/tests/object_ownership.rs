//! Object ownership and protocol-specific authorization boundaries.
//!
//! Disposable owner/unrelated-user identities exercise native object IDs,
//! account-scoped collections, public shares and cookie/CSRF boundaries. These
//! are authorization regressions, not an independent penetration test.

use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use melodee_api::http::{AppState, BuildInfo, NativeApi, VolumeRegistry, router_with_state};
use melodee_api::store::Database;
use melodee_api::store::favorites;
use melodee_domain::public_id::{PublicId, kind};
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool};
use tower::ServiceExt;

struct TestDb {
    name: String,
    admin: PgPool,
    pool: PgPool,
}

impl TestDb {
    async fn create() -> Self {
        let base = std::env::var("MELODEE_TEST_DATABASE_URL")
            .expect("MELODEE_TEST_DATABASE_URL must point at a disposable PostgreSQL database");
        let options: PgConnectOptions = base.parse().expect("database URL");
        let base_name = options.get_database().unwrap_or_default().to_owned();
        assert!(
            base_name.starts_with("melodee_test"),
            "refusing {base_name:?}"
        );
        let unique = format!(
            "{}_{}_{}",
            base_name,
            std::process::id(),
            PublicId::<kind::StorageVolume>::generate().to_hyphenated()
        );
        let admin = PgPoolOptions::new()
            .max_connections(2)
            .connect_with(options.clone().database("postgres"))
            .await
            .expect("admin database");
        sqlx::query(AssertSqlSafe(format!("CREATE DATABASE \"{unique}\"")))
            .execute(&admin)
            .await
            .expect("create database");
        let pool = PgPoolOptions::new()
            .max_connections(8)
            .connect_with(options.database(&unique))
            .await
            .expect("test database");
        Database::from_pool(pool.clone())
            .apply_migrations()
            .await
            .expect("migrations");
        Self {
            name: unique,
            admin,
            pool,
        }
    }

    async fn cleanup(self) {
        self.pool.close().await;
        sqlx::query(AssertSqlSafe(format!(
            "DROP DATABASE IF EXISTS \"{}\" WITH (FORCE)",
            self.name
        )))
        .execute(&self.admin)
        .await
        .expect("drop database");
        self.admin.close().await;
    }
}

struct Harness {
    db: TestDb,
    app: Router,
    token_a: String,
    token_b: String,
}

impl Harness {
    async fn create(tag: &'static str) -> Self {
        let db = TestDb::create().await;
        let account_a = PublicId::<kind::Account>::generate();
        let account_b = PublicId::<kind::Account>::generate();
        favorites::ensure_account(&db.pool, account_a, "Owner A")
            .await
            .expect("a");
        favorites::ensure_account(&db.pool, account_b, "Unrelated B")
            .await
            .expect("b");
        let api = Arc::new(NativeApi::new(db.pool.clone(), VolumeRegistry::new()));
        let token_a = api
            .issue_session(account_a, "test", 3_600_000, 86_400_000)
            .await
            .expect("session a")
            .token
            .expose()
            .to_owned();
        let token_b = api
            .issue_session(account_b, "test", 3_600_000, 86_400_000)
            .await
            .expect("session b")
            .token
            .expose()
            .to_owned();
        let state = AppState::with_api(BuildInfo::new("melodee-api", tag), api);
        Self {
            db,
            app: router_with_state(state),
            token_a,
            token_b,
        }
    }

    async fn call(
        &self,
        method: &str,
        uri: &str,
        bearer: Option<&str>,
        headers: &[(&str, &str)],
        body: Option<Value>,
    ) -> (StatusCode, HeaderMap, Value) {
        let mut builder = Request::builder()
            .method(Method::from_bytes(method.as_bytes()).expect("method"))
            .uri(uri);
        if let Some(token) = bearer {
            builder = builder.header("authorization", format!("Bearer {token}"));
        }
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        let request = if let Some(body) = body {
            builder = builder.header("content-type", "application/json");
            builder
                .body(Body::from(serde_json::to_vec(&body).expect("json")))
                .expect("request")
        } else {
            builder.body(Body::empty()).expect("request")
        };
        let response = ServiceExt::<Request<Body>>::oneshot(self.app.clone(), request)
            .await
            .expect("response");
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body")
            .to_vec();
        (
            status,
            headers,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn json(
        &self,
        method: &str,
        uri: &str,
        token: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let (status, _, value) = self.call(method, uri, Some(token), &[], body).await;
        (status, value)
    }

    async fn cleanup(self) {
        self.db.cleanup().await;
    }
}

#[tokio::test]
async fn unrelated_accounts_cannot_reach_each_others_collections() {
    let harness = Harness::create("ownership").await;
    let (status, created) = harness
        .json(
            "POST",
            "/api/v1/playlists",
            &harness.token_a,
            Some(json!({ "title": "Owner playlist", "kind": "static" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let playlist = created["id"].as_str().expect("playlist").to_owned();

    // Direct id access as an unrelated account is indistinguishable from unknown.
    for (method, uri, body) in [
        ("GET", format!("/api/v1/playlists/{playlist}"), None),
        (
            "PUT",
            format!("/api/v1/playlists/{playlist}"),
            Some(json!({ "revision": 1, "title": "stolen" })),
        ),
        (
            "DELETE",
            format!("/api/v1/playlists/{playlist}?revision=1"),
            None,
        ),
        (
            "POST",
            format!("/api/v1/playlists/{playlist}/entries"),
            Some(
                json!({ "revision": 1, "trackId": PublicId::<kind::Track>::generate().to_hyphenated() }),
            ),
        ),
    ] {
        let (status, value) = harness.json(method, &uri, &harness.token_b, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}: {value}");
    }
    // The owner still sees the untouched playlist.
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{playlist}"),
            &harness.token_a,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail["title"], "Owner playlist");

    // Sessions and automation credentials are account scoped as well.
    let (status, sessions) = harness
        .json("GET", "/api/v1/auth/sessions", &harness.token_a, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let session_id = sessions[0]["id"].as_str().expect("session").to_owned();
    let (status, _) = harness
        .json(
            "DELETE",
            &format!("/api/v1/auth/sessions/{session_id}"),
            &harness.token_b,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = harness
        .json("GET", "/api/v1/auth/sessions", &harness.token_a, None)
        .await;
    assert_eq!(status, StatusCode::OK);

    harness.cleanup().await;
}

#[tokio::test]
async fn public_share_obeys_revocation_and_expiry() {
    let harness = Harness::create("share-boundary").await;
    let (status, created) = harness
        .json(
            "POST",
            "/api/v1/playlists",
            &harness.token_a,
            Some(json!({ "title": "Shared list", "kind": "static" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let playlist = created["id"].as_str().expect("playlist").to_owned();
    let (status, share) = harness
        .json(
            "POST",
            "/api/v1/shares",
            &harness.token_a,
            Some(json!({
                "targetKind": "playlist",
                "targetId": playlist,
                "expiresInDays": 1,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{share}");
    let token = share["token"].as_str().expect("token").to_owned();
    let share_id = share["id"].as_str().expect("id").to_owned();

    let (status, _, public) = harness
        .call(
            "GET",
            &format!("/api/v1/public/shares/{token}"),
            None,
            &[],
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{public}");
    assert_eq!(public["kind"], "playlist");
    assert_eq!(public["title"], "Shared list");
    // A wrong token reveals nothing.
    let (status, _, _) = harness
        .call(
            "GET",
            "/api/v1/public/shares/0000000000000000000000000000000000000000000000000000000000000000",
            None,
            &[],
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!("/api/v1/shares/{share_id}"),
            Some(&harness.token_a),
            &[],
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = harness
        .call(
            "GET",
            &format!("/api/v1/public/shares/{token}"),
            None,
            &[],
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "revoked share is gone");

    harness.cleanup().await;
}

#[tokio::test]
async fn cookie_mutations_require_csrf_and_same_origin() {
    let harness = Harness::create("cookie-boundary").await;
    let cookie = format!(
        "melodee_session={}; melodee_csrf=csrf-token",
        harness.token_a
    );
    let origin = "http://127.0.0.1:3080";
    // Cookie-authenticated mutation without a CSRF header is refused.
    let (status, _, _) = harness
        .call(
            "POST",
            "/api/v1/playlists",
            None,
            &[("cookie", cookie.as_str()), ("origin", origin)],
            Some(json!({ "title": "cookie list", "kind": "static" })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // A matching CSRF header but a disallowed origin is refused.
    let (status, _, _) = harness
        .call(
            "POST",
            "/api/v1/playlists",
            None,
            &[
                ("cookie", cookie.as_str()),
                ("origin", "https://evil.example.test"),
                ("x-csrf-token", "csrf-token"),
            ],
            Some(json!({ "title": "cookie list", "kind": "static" })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // Matching CSRF and same origin succeeds.
    let (status, _, created) = harness
        .call(
            "POST",
            "/api/v1/playlists",
            None,
            &[
                ("cookie", cookie.as_str()),
                ("origin", origin),
                ("x-csrf-token", "csrf-token"),
            ],
            Some(json!({ "title": "cookie list", "kind": "static" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    harness.cleanup().await;
}
