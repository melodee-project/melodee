//! Authentication/authorization security regressions (S0-06/S3).
//!
//! Bounded in-process tests over a disposable PostgreSQL database. They cover
//! transport authentication, admin capability gating, automation scope gating
//! and correlation/error behavior; they are not an independent penetration test.

use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use melodee_api::auth::automation;
use melodee_api::http::{AppState, BuildInfo, NativeApi, VolumeRegistry, router_with_state};
use melodee_api::storage::Volume;
use melodee_api::store::Database;
use melodee_api::store::favorites;
use melodee_api::store::reporting::RecordOutcome;
use melodee_api::store::storage::{self as storage_store, NewVolume};
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool};
use tower::ServiceExt;

async fn issue_scoped_token(
    pool: &PgPool,
    account: PublicId<kind::Account>,
    scopes: &[&str],
    now: Timestamp,
) -> String {
    let scopes: Vec<String> = scopes.iter().map(|scope| (*scope).to_owned()).collect();
    automation::issue(
        pool,
        melodee_api::auth::AccountId::from_public(account),
        "security-scope",
        "security scope test",
        &scopes,
        Timestamp::from_millis(now.as_millis().saturating_add(3_600_000)),
        "security-test",
        now,
    )
    .await
    .expect("token")
    .token
    .expose()
    .to_owned()
}

struct TestDb {
    name: String,
    admin: PgPool,
    pool: PgPool,
}

impl TestDb {
    async fn create() -> Self {
        let base = std::env::var("MELODEE_TEST_DATABASE_URL").expect(
            "MELODEE_TEST_DATABASE_URL must point at a disposable PostgreSQL database \
             (run `scripts/dev-db.sh run --test security`)",
        );
        let options: PgConnectOptions = base.parse().expect("database URL");
        let base_name = options.get_database().unwrap_or_default().to_owned();
        assert!(base_name.starts_with("melodee_test"), "refusing database");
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

struct Space {
    root: PathBuf,
    volume: Volume,
    volume_id: i64,
}

impl Space {
    async fn create(db: &TestDb) -> Self {
        let root = std::env::temp_dir().join(format!(
            "melodee-security-{}-{}",
            std::process::id(),
            PublicId::<kind::StorageVolume>::generate()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("root");
        let volume = Volume::initialise(&root, PublicId::generate()).expect("volume");
        let volume_id = match storage_store::register_volume(
            &db.pool,
            &NewVolume {
                public_id: volume.public_id(),
                name: "security",
                kind: "local",
                mount_path: volume.root().to_string_lossy().as_ref(),
                identity_marker: ".melodee-volume",
                filesystem_device: Some("8:9"),
            },
        )
        .await
        .expect("volume row")
        {
            RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
        };
        Self {
            root,
            volume,
            volume_id,
        }
    }
}

impl Drop for Space {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

struct Harness {
    db: TestDb,
    _space: Space,
    app: Router,
    account: PublicId<kind::Account>,
    token: String,
}

impl Harness {
    async fn create() -> Self {
        let db = TestDb::create().await;
        let space = Space::create(&db).await;
        let account = PublicId::<kind::Account>::generate();
        favorites::ensure_account(&db.pool, account, "Security Tester")
            .await
            .expect("account");
        let mut volumes = VolumeRegistry::new();
        volumes.register(space.volume_id, space.volume.clone());
        let api = Arc::new(NativeApi::new(db.pool.clone(), volumes));
        let token = api
            .issue_session(account, "test", 3_600_000, 86_400_000)
            .await
            .expect("session")
            .token
            .expose()
            .to_owned();
        let state = AppState::with_api(BuildInfo::new("melodee-api", "test"), Arc::clone(&api));
        Self {
            db,
            _space: space,
            app: router_with_state(state),
            account,
            token,
        }
    }

    async fn call(
        &self,
        method: &str,
        uri: &str,
        token: Option<&str>,
    ) -> (StatusCode, HeaderMap, Vec<u8>) {
        let mut builder = Request::builder()
            .method(Method::from_bytes(method.as_bytes()).expect("method"))
            .uri(uri);
        if let Some(token) = token {
            builder = builder.header("authorization", format!("Bearer {token}"));
        }
        let response = self
            .app
            .clone()
            .oneshot(builder.body(Body::empty()).expect("request"))
            .await
            .expect("response");
        let status = response.status();
        let headers = response.headers().clone();
        let body = to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body")
            .to_vec();
        (status, headers, body)
    }

    async fn call_json(
        &self,
        method: &str,
        uri: &str,
        token: Option<&str>,
        body: serde_json::Value,
    ) -> StatusCode {
        let mut builder = Request::builder()
            .method(Method::from_bytes(method.as_bytes()).expect("method"))
            .uri(uri)
            .header("content-type", "application/json");
        if let Some(token) = token {
            builder = builder.header("authorization", format!("Bearer {token}"));
        }
        let response = self
            .app
            .clone()
            .oneshot(
                builder
                    .body(Body::from(serde_json::to_vec(&body).expect("json")))
                    .expect("request"),
            )
            .await
            .expect("response");
        response.status()
    }

    async fn cleanup(self) {
        self.db.cleanup().await;
    }
}

#[tokio::test]
async fn protected_routes_reject_missing_or_malformed_bearer_tokens() {
    let harness = Harness::create().await;
    for (path, token) in [
        ("/api/v1/tracks", None),
        ("/api/v1/favorites", None),
        ("/api/v1/admin/job-controls", None),
        ("/api/v1/tracks", Some("not-a-token")),
        (
            "/api/v1/tracks",
            Some("0000000000000000000000000000000000000000000000000000000000000000"),
        ),
    ] {
        let (status, headers, body) = harness.call("GET", path, token).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path} {token:?}");
        assert!(
            headers
                .get("x-request-id")
                .and_then(|value| value.to_str().ok())
                .is_some_and(|value| !value.is_empty()),
            "correlation id must be echoed"
        );
        let error: serde_json::Value = serde_json::from_slice(&body).expect("error json");
        assert_eq!(error["error"]["code"], "unauthenticated");
    }
    harness.cleanup().await;
}

#[tokio::test]
async fn session_without_capability_cannot_reach_admin_surfaces() {
    let harness = Harness::create().await;
    for path in [
        "/api/v1/admin/job-controls",
        "/api/v1/admin/reviews",
        "/api/v1/admin/storage/volumes",
        "/api/v1/admin/reports/catalog",
        "/api/v1/admin/corrections/export",
    ] {
        let (status, _, body) = harness.call("GET", path, Some(&harness.token)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
        let error: serde_json::Value = serde_json::from_slice(&body).expect("error json");
        assert_eq!(error["error"]["code"], "forbidden", "{path}");
    }
    harness.cleanup().await;
}

#[tokio::test]
async fn automation_token_scopes_cannot_escalate_to_admin_or_mutation() {
    let harness = Harness::create().await;
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    let issued = automation::issue(
        &harness.db.pool,
        melodee_api::auth::AccountId::from_public(harness.account),
        "security-read",
        "security regression",
        &["catalog.read".to_owned()],
        Timestamp::from_millis(now.as_millis().saturating_add(3_600_000)),
        "security-test",
        now,
    )
    .await
    .expect("automation token");
    let token = issued.token.expose();
    let (status, _, _) = harness.call("GET", "/api/v1/tracks", Some(token)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = harness
        .call("GET", "/api/v1/admin/job-controls", Some(token))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, _) = harness
        .call("GET", "/api/v1/auth/sessions", Some(token))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    harness.cleanup().await;
}

#[tokio::test]
async fn public_surfaces_do_not_require_a_session_but_invalid_cursors_are_bounded() {
    let harness = Harness::create().await;
    let (status, _, _) = harness.call("GET", "/api/v1/openapi.json", None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = harness.call("GET", "/healthz", None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = harness
        .call("GET", "/api/v1/tracks?limit=0", Some(&harness.token))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = harness
        .call(
            "GET",
            "/api/v1/tracks?cursor=not-a-cursor",
            Some(&harness.token),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn automation_admin_scopes_are_granular_and_intersect_account_capabilities() {
    use melodee_api::store::operations;

    let harness = Harness::create().await;
    for capability in [
        "admin_reports",
        "admin_jobs",
        "admin_storage",
        "admin_catalog",
    ] {
        operations::grant_capability(
            &harness.db.pool,
            harness.account,
            capability,
            "test-bootstrap",
        )
        .await
        .expect("capability");
    }
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    let reporting =
        issue_scoped_token(&harness.db.pool, harness.account, &["reporting.read"], now).await;
    let (status, _, _) = harness
        .call("GET", "/api/v1/admin/reports/catalog", Some(&reporting))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = harness
        .call("GET", "/api/v1/admin/job-controls", Some(&reporting))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let read =
        issue_scoped_token(&harness.db.pool, harness.account, &["operations.read"], now).await;
    let (status, _, _) = harness
        .call("GET", "/api/v1/admin/job-controls", Some(&read))
        .await;
    assert_eq!(status, StatusCode::OK);
    // Storage administration is interactive-only: an operations scope never
    // delegates the admin_storage capability.
    let (status, _, _) = harness
        .call("GET", "/api/v1/admin/storage/volumes", Some(&read))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let write = issue_scoped_token(
        &harness.db.pool,
        harness.account,
        &["operations.write"],
        now,
    )
    .await;
    let schedule = serde_json::json!({
        "kind": "cleanup",
        "intervalMs": 60_000,
        "nextRunAtMillis": now.as_millis().saturating_add(60_000),
        "overlapPolicy": "coalesce",
    });
    let status = harness
        .call_json(
            "POST",
            "/api/v1/admin/job-schedules",
            Some(&write),
            schedule.clone(),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let status = harness
        .call_json(
            "POST",
            "/api/v1/admin/job-schedules",
            Some(&reporting),
            schedule.clone(),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, _) = harness
        .call("GET", "/api/v1/admin/reports/catalog", Some(&write))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, _) = harness
        .call(
            "DELETE",
            "/api/v1/auth/automation-tokens/self",
            Some(&write),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = harness
        .call("GET", "/api/v1/admin/reports/catalog", Some(&write))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // A scope that depends on an administrative capability cannot be delegated
    // by an account that does not hold it.
    let other = PublicId::<kind::Account>::generate();
    favorites::ensure_account(&harness.db.pool, other, "No Capabilities")
        .await
        .expect("other account");
    let other_scopes = vec!["operations.write".to_owned()];
    assert!(matches!(
        automation::issue(
            &harness.db.pool,
            melodee_api::auth::AccountId::from_public(other),
            "undelegable",
            "must be refused",
            &other_scopes,
            Timestamp::from_millis(now.as_millis().saturating_add(3_600_000)),
            "security-test",
            now,
        )
        .await,
        Err(automation::AutomationError::Forbidden(_))
    ));

    // A credential issued while the account was authorized loses access as soon
    // as the capability is revoked, even though its own scopes are unchanged.
    let revocable = issue_scoped_token(
        &harness.db.pool,
        harness.account,
        &["operations.write"],
        now,
    )
    .await;
    operations::revoke_capability(&harness.db.pool, harness.account, "admin_jobs", "test")
        .await
        .expect("revoke");
    let status = harness
        .call_json(
            "POST",
            "/api/v1/admin/job-schedules",
            Some(&revocable),
            schedule,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    harness.cleanup().await;
}

#[tokio::test]
async fn limited_capability_accounts_only_reach_their_administration() {
    use melodee_api::store::operations;

    let harness = Harness::create().await;
    operations::grant_capability(&harness.db.pool, harness.account, "admin_reports", "test")
        .await
        .expect("grant");
    let surfaces = [
        ("/api/v1/admin/reports/catalog", StatusCode::OK),
        ("/api/v1/admin/jobs", StatusCode::FORBIDDEN),
        ("/api/v1/admin/storage/volumes", StatusCode::FORBIDDEN),
        ("/api/v1/admin/accounts", StatusCode::FORBIDDEN),
        ("/api/v1/admin/providers/circuits", StatusCode::FORBIDDEN),
        ("/api/v1/admin/reviews", StatusCode::FORBIDDEN),
        ("/api/v1/admin/metrics", StatusCode::FORBIDDEN),
        ("/api/v1/admin/job-schedules", StatusCode::FORBIDDEN),
    ];
    for (path, expected) in surfaces {
        let (status, _, body) = harness.call("GET", path, Some(&harness.token)).await;
        assert_eq!(
            status,
            expected,
            "{path} returned {} ({})",
            status.as_u16(),
            String::from_utf8_lossy(&body)
        );
    }

    // Revoking the capability takes effect on the next request.
    operations::revoke_capability(&harness.db.pool, harness.account, "admin_reports", "test")
        .await
        .expect("revoke");
    let (status, _, _) = harness
        .call("GET", "/api/v1/admin/reports/catalog", Some(&harness.token))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Disabling the account invalidates the session entirely.
    sqlx::query("UPDATE account SET status = 'disabled' WHERE public_id = $1")
        .bind(harness.account.as_uuid())
        .execute(&harness.db.pool)
        .await
        .expect("disable");
    let (status, _, _) = harness
        .call("GET", "/api/v1/admin/jobs", Some(&harness.token))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    harness.cleanup().await;
}

fn operation_uri(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut rest = path;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('}') else {
            break;
        };
        out.push_str(&PublicId::<kind::Track>::generate().to_hyphenated());
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    out
}

fn error_code(body: &[u8]) -> Option<String> {
    serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|value| value["error"]["code"].as_str().map(str::to_owned))
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one explicit inventory/matrix test
async fn every_published_admin_operation_is_behaviorally_authorized() {
    use melodee_api::http::api::{
        admin_capability_for, automation_scope_for, interactive_only_admin,
    };
    use melodee_api::store::operations;

    let document: serde_json::Value =
        serde_json::from_str(include_str!("../openapi/v1/openapi.json")).expect("openapi");
    let mut operations: Vec<(String, String)> = Vec::new();
    for (path, item) in document["paths"].as_object().expect("paths") {
        if !path.starts_with("/api/v1/admin/") {
            continue;
        }
        for method in ["get", "post", "put", "delete", "patch"] {
            if item.get(method).is_some() {
                operations.push((method.to_ascii_uppercase(), path.clone()));
            }
        }
    }
    assert!(
        operations.len() >= 60,
        "admin inventory is unexpectedly small: {}",
        operations.len()
    );

    // Negative control: every published operation must be explicitly classified
    // either by a runtime automation scope or as interactive-only. Adding an
    // administrative route without an authorization classification fails here.
    for (method, path) in &operations {
        assert!(
            automation_scope_for(method, path).is_some() || interactive_only_admin(method, path),
            "unclassified administrative operation: {method} {path}"
        );
        assert!(
            admin_capability_for(path).is_some(),
            "administrative operation has no capability gate: {method} {path}"
        );
    }

    let harness = Harness::create().await;
    for capability in operations::CAPABILITIES {
        operations::grant_capability(&harness.db.pool, harness.account, capability, "test")
            .await
            .expect("grant");
    }
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    // An ordinary authenticated account with no administrative grants.
    let ordinary = PublicId::<kind::Account>::generate();
    favorites::ensure_account(&harness.db.pool, ordinary, "Ordinary Tester")
        .await
        .expect("ordinary account");
    let ordinary_token = NativeApi::new(harness.db.pool.clone(), VolumeRegistry::new())
        .issue_session(ordinary, "test", 3_600_000, 86_400_000)
        .await
        .expect("ordinary session")
        .token
        .expose()
        .to_owned();
    // A fully scoped automation credential issued by the privileged account.
    let all_scopes: Vec<String> = automation::SCOPES
        .iter()
        .map(|scope| (*scope).to_owned())
        .collect();
    let scoped_token = automation::issue(
        &harness.db.pool,
        melodee_api::auth::AccountId::from_public(harness.account),
        "inventory",
        "authorization inventory",
        &all_scopes,
        Timestamp::from_millis(now.as_millis().saturating_add(3_600_000)),
        "security-test",
        now,
    )
    .await
    .expect("scoped token")
    .token
    .expose()
    .to_owned();

    for (method, path) in &operations {
        let uri = operation_uri(path);
        let (status, _, _) = harness.call(method, &uri, None).await;
        assert_eq!(
            status,
            StatusCode::UNAUTHORIZED,
            "anonymous {method} {uri} must be unauthenticated"
        );
        let (status, _, _) = harness.call(method, &uri, Some(&ordinary_token)).await;
        assert_eq!(
            status,
            StatusCode::FORBIDDEN,
            "ordinary account {method} {uri} must be forbidden"
        );
        let (status, _, body) = harness.call(method, &uri, Some(&harness.token)).await;
        assert!(
            status != StatusCode::UNAUTHORIZED && status != StatusCode::FORBIDDEN,
            "authorized administrator {method} {uri} was rejected with {status}: {}",
            String::from_utf8_lossy(&body)
        );
        let (status, _, body) = harness.call(method, &uri, Some(&scoped_token)).await;
        if interactive_only_admin(method, path) {
            assert_eq!(
                status,
                StatusCode::FORBIDDEN,
                "interactive-only {method} {uri} is not delegable to automation"
            );
        } else {
            assert!(
                status != StatusCode::UNAUTHORIZED,
                "scoped automation {method} {uri} was unauthenticated"
            );
            if status == StatusCode::FORBIDDEN {
                assert_eq!(
                    error_code(&body).as_deref(),
                    Some("reauthentication_required"),
                    "scoped automation {method} {uri} was forbidden for a scope/capability reason"
                );
            }
        }
    }

    harness.cleanup().await;
}

#[tokio::test]
async fn sensitive_admin_mutations_require_recent_interactive_proof() {
    use melodee_api::store::operations;

    let harness = Harness::create().await;
    for capability in ["admin_catalog", "admin_accounts"] {
        operations::grant_capability(&harness.db.pool, harness.account, capability, "test")
            .await
            .expect("grant");
    }
    let track = PublicId::<kind::Track>::generate().to_hyphenated();
    let merge = format!("/api/v1/admin/tracks/{track}/merge");
    let body = serde_json::json!({ "targetTrackId": PublicId::<kind::Track>::generate().to_hyphenated(), "reason": "test" });

    // A fresh interactive session passes the freshness gate (the operation may
    // still fail on a missing object, which is not an authorization failure).
    let status = harness
        .call_json("POST", &merge, Some(&harness.token), body.clone())
        .await;
    assert_ne!(status, StatusCode::FORBIDDEN, "{status}");

    // The same operation is refused when the session proof is older than the
    // five-minute window, even though the capability is still granted.
    sqlx::query(
        "UPDATE auth_session_family SET created_at = now() - interval '10 minutes', \
                reauthenticated_at = now() - interval '10 minutes' \
         WHERE account_id = (SELECT id FROM account WHERE public_id = $1)",
    )
    .bind(harness.account.as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("age session");
    let (status, _, body_bytes) = harness.call("POST", &merge, Some(&harness.token)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        error_code(&body_bytes).as_deref(),
        Some("reauthentication_required")
    );

    // An automation credential cannot satisfy step-up regardless of its scopes.
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    let scoped = issue_scoped_token(
        &harness.db.pool,
        harness.account,
        &["catalog.admin.write"],
        now,
    )
    .await;
    let (status, _, body_bytes) = harness.call("POST", &merge, Some(&scoped)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        error_code(&body_bytes).as_deref(),
        Some("reauthentication_required")
    );

    harness.cleanup().await;
}
