//! One-time credential finalization failures and safe recovery.
//!
//! These tests exercise the split between consuming a one-time credential,
//! revoking prior state and issuing the replacement grant. A failure after
//! consumption must not permanently lock the user out, and a retry must not
//! duplicate a grant.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use melodee_api::auth::AccountId;
use melodee_api::auth::magic_link::{self, MagicLinkDelivery, MagicLinkPurpose};
use melodee_api::http::{AppState, BuildInfo, NativeApi, VolumeRegistry, router_with_state};
use melodee_api::store::Database;
use melodee_api::store::favorites;
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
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
        let base = std::env::var("MELODEE_TEST_DATABASE_URL").expect(
            "MELODEE_TEST_DATABASE_URL must point at a disposable PostgreSQL database \
             (run with scripts/dev-db.sh)",
        );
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
    account: PublicId<kind::Account>,
    token: String,
    delivered: Arc<tokio::sync::Mutex<Vec<(MagicLinkPurpose, String)>>>,
}

impl Harness {
    async fn create(tag: &'static str) -> Self {
        let db = TestDb::create().await;
        let account = PublicId::<kind::Account>::generate();
        favorites::ensure_account(&db.pool, account, "Recovery User")
            .await
            .expect("account");
        let delivered = Arc::new(tokio::sync::Mutex::new(Vec::new()));
        let capture = Arc::clone(&delivered);
        let delivery: MagicLinkDelivery = Arc::new(
            move |_email: String, token: String, purpose: MagicLinkPurpose, _expires: Timestamp| {
                let capture = Arc::clone(&capture);
                Box::pin(async move {
                    capture.lock().await.push((purpose, token));
                    Ok(())
                })
            },
        );
        let mut api = NativeApi::new(db.pool.clone(), VolumeRegistry::new());
        api = api.with_magic_link_delivery(delivery);
        api = api.with_public_base_url("http://127.0.0.1:3080");
        let api = Arc::new(api);
        let token = api
            .issue_session(account, "test", 3_600_000, 86_400_000)
            .await
            .expect("session")
            .token
            .expose()
            .to_owned();
        let state = AppState::with_api(BuildInfo::new("melodee-api", tag), api);
        Self {
            db,
            app: router_with_state(state),
            account,
            token,
            delivered,
        }
    }

    async fn json(&self, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        let mut builder = Request::builder()
            .method(Method::from_bytes(method.as_bytes()).expect("method"))
            .uri(uri);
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
        let bytes = to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body")
            .to_vec();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn json_with_token(
        &self,
        method: &str,
        uri: &str,
        token: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut builder = Request::builder()
            .method(Method::from_bytes(method.as_bytes()).expect("method"))
            .uri(uri)
            .header("authorization", format!("Bearer {token}"));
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
        let bytes = to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body")
            .to_vec();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn wait_for_link(&self, purpose: MagicLinkPurpose) -> String {
        for _ in 0..200 {
            {
                let delivered = self.delivered.lock().await;
                if let Some((_, token)) = delivered.iter().find(|(p, _)| *p == purpose) {
                    return token.clone();
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("link was not delivered");
    }

    async fn set_status(&self, status: &str) {
        sqlx::query("UPDATE account SET status = $2 WHERE public_id = $1")
            .bind(self.account.as_uuid())
            .bind(status)
            .execute(&self.db.pool)
            .await
            .expect("status");
    }

    async fn cleanup(self) {
        self.db.cleanup().await;
    }
}

#[tokio::test]
async fn recovery_consumption_rolls_back_when_issuance_fails() {
    let harness = Harness::create("recovery-retry").await;
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    magic_link::add_contact(
        &harness.db.pool,
        AccountId::from_public(harness.account),
        "recovery@example.test",
        true,
        now,
    )
    .await
    .expect("contact");
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/recovery",
            Some(json!({ "email": "recovery@example.test" })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let token = harness.wait_for_link(MagicLinkPurpose::Recovery).await;

    // Issuance fails because the account was disabled after delivery.
    harness.set_status("disabled").await;
    let (status, error) = harness
        .json(
            "POST",
            "/api/v1/auth/recovery/confirm",
            Some(json!({ "token": token })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{error}");
    harness.set_status("active").await;

    // Atomic rollback left the token unconsumed: no permanent lockout, and
    // exactly one session is created by the successful retry.
    let (status, issued) = harness
        .json(
            "POST",
            "/api/v1/auth/recovery/confirm",
            Some(json!({ "token": token })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{issued}");
    let access = issued["token"]
        .as_str()
        .or_else(|| issued["accessToken"].as_str())
        .expect("session credential");
    assert_ne!(access, "");
    let (status, _) = harness
        .json_with_token("GET", "/api/v1/capabilities", access, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    // A third confirmation is genuinely consumed.
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/recovery/confirm",
            Some(json!({ "token": token })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let sessions: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM auth_session_family WHERE account_id = \
         (SELECT id FROM account WHERE public_id = $1)",
    )
    .bind(harness.account.as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("sessions");
    assert_eq!(
        sessions, 2,
        "harness session plus exactly one recovery session"
    );
    harness.cleanup().await;
}

#[tokio::test]
async fn device_approval_rolls_back_when_credential_issuance_fails() {
    let harness = Harness::create("device-retry").await;
    let (status, started) = harness
        .json(
            "POST",
            "/api/v1/auth/device/code",
            Some(json!({ "clientId": "melodee-cli", "scopes": ["catalog.read"] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{started}");
    let device_code = started["deviceCode"].as_str().expect("code").to_owned();
    let user_code = started["userCode"].as_str().expect("user code").to_owned();
    let (status, approved) = harness
        .json_with_token(
            "POST",
            "/api/v1/auth/device/approve",
            &harness.token,
            Some(json!({
                "userCode": user_code,
                "clientId": "melodee-cli",
                "scopes": ["catalog.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{approved}");

    // The credential cannot be issued while the account is disabled.
    harness.set_status("disabled").await;
    let (status, error) = harness
        .json(
            "POST",
            "/api/v1/auth/device/token",
            Some(json!({ "clientId": "melodee-cli", "deviceCode": device_code })),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "a disabled account cannot turn an approval into a credential: {error}"
    );
    assert_eq!(error["error"]["code"], "device_unavailable");
    harness.set_status("active").await;

    // The approval was never consumed; the retry yields exactly one credential.
    let (status, token) = harness
        .json(
            "POST",
            "/api/v1/auth/device/token",
            Some(json!({ "clientId": "melodee-cli", "deviceCode": device_code })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{token}");
    let access = token["accessToken"].as_str().expect("access token");
    let (status, _) = harness
        .json_with_token("GET", "/api/v1/tracks", access, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, replay) = harness
        .json(
            "POST",
            "/api/v1/auth/device/token",
            Some(json!({ "clientId": "melodee-cli", "deviceCode": device_code })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(replay["error"]["code"], "expired_token");
    let tokens: i64 = sqlx::query_scalar("SELECT count(*) FROM auth_automation_token")
        .fetch_one(&harness.db.pool)
        .await
        .expect("tokens");
    assert_eq!(tokens, 1);
    harness.cleanup().await;
}

async fn confirm_once(app: Router, token: String) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/auth/recovery/confirm")
        .header("content-type", "application/json")
        .body(Body::from(
            serde_json::to_vec(&json!({ "token": token })).expect("json"),
        ))
        .expect("request");
    let response = ServiceExt::<Request<Body>>::oneshot(app, request)
        .await
        .expect("response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body")
        .to_vec();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn concurrent_recovery_redeems_the_one_time_link_exactly_once() {
    let harness = Harness::create("recovery-race").await;
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    magic_link::add_contact(
        &harness.db.pool,
        AccountId::from_public(harness.account),
        "race@example.test",
        true,
        now,
    )
    .await
    .expect("contact");
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/recovery",
            Some(json!({ "email": "race@example.test" })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let token = harness.wait_for_link(MagicLinkPurpose::Recovery).await;

    let (first, second) = tokio::join!(
        confirm_once(harness.app.clone(), token.clone()),
        confirm_once(harness.app.clone(), token.clone()),
    );
    let mut statuses = [first.0, second.0];
    statuses.sort_by_key(StatusCode::as_u16);
    assert_eq!(
        statuses,
        [StatusCode::OK, StatusCode::UNAUTHORIZED],
        "exactly one concurrent redemption wins"
    );
    let families: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM auth_session_family WHERE account_id = \
         (SELECT id FROM account WHERE public_id = $1)",
    )
    .bind(harness.account.as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("families");
    assert_eq!(
        families, 2,
        "the harness session plus exactly one recovery grant"
    );
    harness.cleanup().await;
}
