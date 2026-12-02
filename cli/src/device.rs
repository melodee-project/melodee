//! Native device-authorization login/logout/status (C4).

use crate::{
    client::{ApiClient, DevicePoll, DeviceStart},
    credentials::{Persistence, StoredCredential},
    error::{CliError, Result},
    output::safe_text,
    target::Target,
};
use serde_json::{Value, json};
use std::{
    thread,
    time::{Duration, Instant},
};

/// Scopes accepted by the upstream device grant. Generated from the pinned
/// contract's `AutomationScope` schema so the client cannot drift from the
/// published vocabulary.
pub const SCOPES: &[&str] = crate::generated::operations::AUTOMATION_SCOPES;
/// Registered public client identifier.
pub const DEFAULT_CLIENT_ID: &str = "melodee-cli";
/// Upstream device grant lifetime (seconds).
const MAX_WAIT_SLACK: Duration = Duration::from_secs(5);
/// Bound on consecutive network failures while polling.
const TRANSPORT_RETRIES: u8 = 3;

/// Minimal device API surface, implemented by [`ApiClient`] and fakeable in
/// unit tests.
pub trait DeviceApi {
    fn start_device(&self, client_id: &str, scopes: &[String]) -> Result<DeviceStart>;
    fn poll_device(&self, client_id: &str, device_code: &str) -> Result<DevicePoll>;
}

impl DeviceApi for ApiClient {
    fn start_device(&self, client_id: &str, scopes: &[String]) -> Result<DeviceStart> {
        ApiClient::start_device(self, client_id, scopes)
    }
    fn poll_device(&self, client_id: &str, device_code: &str) -> Result<DevicePoll> {
        ApiClient::poll_device(self, client_id, device_code)
    }
}

pub struct LoginOptions {
    pub scopes: Vec<String>,
    pub client_id: String,
    pub timeout_secs: u64,
}

/// Validate and de-duplicate requested scopes. The default is the least
/// privilege needed for C3 read operations.
pub fn validate_scopes(values: &[String]) -> Result<Vec<String>> {
    if values.is_empty() {
        return Ok(vec!["catalog.read".to_owned()]);
    }
    let mut scopes = Vec::new();
    for value in values {
        let value = value.trim();
        if !SCOPES.contains(&value) {
            return Err(CliError::input(format!(
                "unsupported scope {value:?}; allowed: {}",
                SCOPES.join(", ")
            )));
        }
        if !scopes.iter().any(|existing| existing == value) {
            scopes.push(value.to_owned());
        }
    }
    if scopes.is_empty() {
        return Err(CliError::input("at least one scope is required"));
    }
    Ok(scopes)
}

fn validate_client_id(client_id: &str) -> Result<()> {
    if client_id.is_empty() || client_id.len() > 128 || client_id.chars().any(char::is_control) {
        return Err(CliError::input("device client id is invalid"));
    }
    Ok(())
}

fn report(target: &Target, credential: &StoredCredential, storage: &'static str) -> Value {
    json!({
        "authenticated": true,
        "source": "stored",
        "server_url": target.server_url(),
        "profile": target.profile_name(),
        "scopes": credential.scopes.clone(),
        "expires_at_millis": credential.expires_at_millis,
        "issued_at_millis": credential.issued_at_millis,
        "client_id": credential.client_id,
        "account_id": Value::Null,
        "account_id_source": "not exposed by the device token response",
        "storage": storage
    })
}

/// Start a device grant, wait for approval and store the one-time credential.
pub fn login(
    target: &Target,
    api: &dyn DeviceApi,
    persistence: &dyn Persistence,
    options: &LoginOptions,
) -> Result<Value> {
    validate_client_id(&options.client_id)?;
    if target.base.scheme() == "http" && !crate::api::is_loopback(&target.base) {
        return Err(CliError::config(
            "auth login requires HTTPS on a non-loopback server; the issued credential must not cross plaintext HTTP",
        ));
    }
    // A missing or unusable credential backend must be diagnosed before the
    // operator approves a one-time device code; otherwise the grant is consumed
    // and the credential can never be stored.
    persistence.preflight()?;
    let scopes = validate_scopes(&options.scopes)?;
    let started = api.start_device(&options.client_id, &scopes)?;
    eprintln!(
        "To approve Melodee CLI, ask an authorized, recently signed-in session to approve user code {}. Verification URI (server-supplied): {}",
        safe_text(&started.user_code),
        safe_text(&started.verification_uri)
    );
    eprintln!(
        "This code must be approved from an authorized session; the CLI never approves or escalates it itself."
    );

    let deadline = Instant::now() + Duration::from_secs(started.expires_in) + MAX_WAIT_SLACK;
    let mut interval = Duration::from_secs(started.interval.max(1));
    let mut transport_failures = 0u8;
    let mut had_transport_error = false;
    let token = loop {
        if Instant::now() >= deadline {
            return Err(CliError::new(
                "AUTH_EXPIRED",
                6,
                "device authorization expired before approval",
            ));
        }
        match api.poll_device(&options.client_id, &started.device_code) {
            Ok(DevicePoll::Token(token)) => break token,
            Ok(DevicePoll::Pending) => {
                transport_failures = 0;
                thread::sleep(interval);
            }
            Ok(DevicePoll::SlowDown) => {
                transport_failures = 0;
                interval += Duration::from_secs(5);
                thread::sleep(interval);
            }
            Ok(DevicePoll::Denied) => {
                return Err(CliError::new(
                    "AUTH_DENIED",
                    6,
                    "the device authorization was denied",
                ));
            }
            Ok(DevicePoll::Expired) => {
                return Err(CliError::new(
                    "AUTH_EXPIRED",
                    6,
                    if had_transport_error {
                        "the device code expired after a lost poll response; a credential may have been issued, rerun `melodee auth login`"
                    } else {
                        "the device code is expired or already consumed"
                    },
                ));
            }
            Err(error) if error.code == "TRANSPORT_ERROR" => {
                had_transport_error = true;
                transport_failures += 1;
                if transport_failures >= TRANSPORT_RETRIES {
                    return Err(CliError::transport(
                        "device polling lost connectivity; no credential was stored",
                    ));
                }
                thread::sleep(interval);
            }
            Err(error) => return Err(error),
        }
    };

    let lifetime = token.expires_in;
    let granted = token.scopes.clone();
    if granted.is_empty() || granted.iter().any(|scope| !scopes.contains(scope)) {
        return Err(CliError::contract(
            "device grant returned scopes that were not requested",
        ));
    }
    let token = token.token()?;
    let credential = StoredCredential::new(
        target.server_url().to_owned(),
        target.profile.clone(),
        token.clone(),
        granted,
        lifetime,
        options.client_id.clone(),
    );
    if let Err(error) = persistence.save(target.profile_name(), target.server_url(), &credential) {
        // The credential was issued but could not be stored. Best-effort revoke
        // it so a failed login does not leave an orphaned server credential.
        if let Ok(client) = ApiClient::new(target.base.clone(), Some(token), options.timeout_secs) {
            let _ = client.revoke_self();
        }
        return Err(CliError::new(
            "AUTH_STORE_FAILED",
            3,
            format!(
                "credential was issued but could not be stored ({}); it was revoked if the server was reachable",
                error.message
            ),
        ));
    }
    Ok(report(target, &credential, persistence.label()))
}

pub fn status(
    target: &Target,
    persistence: &dyn Persistence,
    timeout_secs: u64,
    verify: bool,
) -> Result<Value> {
    let Some(credential) = persistence.load(target.profile_name(), target.server_url())? else {
        return Ok(json!({
            "authenticated": false,
            "source": "none",
            "server_url": target.server_url(),
            "profile": target.profile_name(),
            "storage": persistence.label()
        }));
    };
    if credential.is_expired() {
        return Ok(json!({
            "authenticated": false,
            "source": "stored",
            "server_url": target.server_url(),
            "profile": target.profile_name(),
            "scopes": credential.scopes.clone(),
            "expires_at_millis": credential.expires_at_millis,
            "expired": true,
            "storage": persistence.label(),
            "account_id": Value::Null
        }));
    }
    let mut value = report(target, &credential, persistence.label());
    if verify {
        let client = ApiClient::new(target.base.clone(), Some(credential.token()?), timeout_secs)?;
        match client.capabilities() {
            Ok(capabilities) => {
                value["verified"] = json!(true);
                value["server_capabilities"] = serde_json::to_value(capabilities)
                    .map_err(|_| CliError::contract("cannot serialize capabilities"))?;
            }
            Err(error) => {
                value["verified"] = json!(false);
                value["verification_error"] = json!({
                    "code": error.code,
                    "server_code": error.server_code,
                    "http_status": error.http_status
                });
            }
        }
    }
    Ok(value)
}

pub fn logout<F>(
    target: &Target,
    persistence: &dyn Persistence,
    local_only: bool,
    revoke: F,
) -> Result<Value>
where
    F: Fn(&crate::token::Token) -> Result<()>,
{
    let Some(credential) = persistence.load(target.profile_name(), target.server_url())? else {
        return Err(CliError::input(
            "no stored credential exists for this server/profile",
        ));
    };
    if local_only {
        let removed = persistence.delete(target.profile_name(), target.server_url())?;
        return Ok(json!({
            "remote_revoked": false,
            "local_removed": removed,
            "server_url": target.server_url(),
            "profile": target.profile_name(),
            "storage": persistence.label(),
            "warning": "local-only logout did not revoke the credential on the server"
        }));
    }
    match revoke(&credential.token()?) {
        Ok(()) => {
            let removed = persistence.delete(target.profile_name(), target.server_url())?;
            Ok(json!({
                "remote_revoked": true,
                "local_removed": removed,
                "server_url": target.server_url(),
                "profile": target.profile_name(),
                "storage": persistence.label()
            }))
        }
        Err(error)
            if matches!(
                error.server_code.as_deref(),
                Some("unauthenticated" | "not_found")
            ) =>
        {
            let removed = persistence.delete(target.profile_name(), target.server_url())?;
            Ok(json!({
                "remote_revoked": false,
                "local_removed": removed,
                "already_invalid": true,
                "server_code": error.server_code,
                "server_url": target.server_url(),
                "profile": target.profile_name(),
                "storage": persistence.label()
            }))
        }
        Err(error) => {
            let reason = error
                .server_code
                .clone()
                .unwrap_or_else(|| error.code.clone());
            Err(CliError::new(
                "AUTH_LOGOUT_REMOTE_FAILED",
                6,
                format!(
                    "server revocation failed ({reason}); the local credential was retained, or retry with --local-only"
                ),
            ))
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::credentials::{Persistence, StoredCredential};
    use crate::token::Token;
    use std::sync::Mutex;

    struct FakePersistence {
        credential: Mutex<Option<StoredCredential>>,
        fail_save: bool,
    }

    impl FakePersistence {
        fn new(credential: Option<StoredCredential>) -> Self {
            Self {
                credential: Mutex::new(credential),
                fail_save: false,
            }
        }
    }

    impl Persistence for FakePersistence {
        fn save(
            &self,
            _profile: Option<&str>,
            _server_url: &str,
            credential: &StoredCredential,
        ) -> Result<()> {
            if self.fail_save {
                return Err(CliError::config("fake store failure"));
            }
            *self.credential.lock().unwrap() = Some(credential.clone());
            Ok(())
        }
        fn load(
            &self,
            _profile: Option<&str>,
            _server_url: &str,
        ) -> Result<Option<StoredCredential>> {
            Ok(self.credential.lock().unwrap().clone())
        }
        fn delete(&self, _profile: Option<&str>, _server_url: &str) -> Result<bool> {
            Ok(self.credential.lock().unwrap().take().is_some())
        }
        fn label(&self) -> &'static str {
            "fake"
        }
    }

    struct FakeApi {
        polls: Mutex<Vec<DevicePoll>>,
    }

    impl DeviceApi for FakeApi {
        fn start_device(&self, _client_id: &str, _scopes: &[String]) -> Result<DeviceStart> {
            Ok(DeviceStart {
                device_code: "d".repeat(64),
                user_code: "ABCD-EFGH".to_owned(),
                verification_uri: "/api/v1/auth/device/approve".to_owned(),
                expires_in: 30,
                interval: 1,
            })
        }
        fn poll_device(&self, _client_id: &str, _device_code: &str) -> Result<DevicePoll> {
            let mut polls = self.polls.lock().unwrap();
            if polls.is_empty() {
                Ok(DevicePoll::Expired)
            } else {
                Ok(polls.remove(0))
            }
        }
    }

    fn target(server: &str) -> Target {
        Target {
            base: reqwest::Url::parse(server).unwrap(),
            profile: Some("home".to_owned()),
        }
    }

    fn options(scopes: Vec<&str>) -> LoginOptions {
        LoginOptions {
            scopes: scopes.into_iter().map(str::to_owned).collect(),
            client_id: DEFAULT_CLIENT_ID.to_owned(),
            timeout_secs: 2,
        }
    }

    fn token_poll() -> DevicePoll {
        DevicePoll::Token(crate::client::DeviceToken {
            access_token: "0123456789abcdef0123456789abcdef".to_owned(),
            token_type: "Bearer".to_owned(),
            expires_in: 3600,
            scopes: vec!["catalog.read".to_owned()],
        })
    }

    #[test]
    fn scopes_default_to_read_and_are_validated_and_deduplicated() {
        assert_eq!(validate_scopes(&[]).unwrap(), ["catalog.read"]);
        assert_eq!(
            validate_scopes(&["catalog.read".to_owned(), "catalog.read".to_owned()]).unwrap(),
            ["catalog.read"]
        );
        assert!(
            validate_scopes(&["admin".to_owned()]).is_err(),
            "unknown scope must be rejected"
        );
    }

    #[test]
    fn successful_login_stores_the_credential_without_printing_the_token() {
        let persistence = FakePersistence::new(None);
        let api = FakeApi {
            polls: Mutex::new(vec![token_poll()]),
        };
        let value = login(
            &target("https://music.example.test/"),
            &api,
            &persistence,
            &options(vec!["catalog.read"]),
        )
        .unwrap();
        assert_eq!(value["authenticated"], true);
        assert_eq!(value["source"], "stored");
        assert_eq!(value["profile"], "home");
        assert!(!value.to_string().contains("0123456789abcdef"));
        let stored = persistence.credential.lock().unwrap().clone().unwrap();
        assert_eq!(stored.scopes, ["catalog.read"]);
        assert_eq!(stored.profile.as_deref(), Some("home"));
    }

    struct PreflightFailure;

    impl Persistence for PreflightFailure {
        fn preflight(&self) -> Result<()> {
            Err(CliError::config(
                "interactive credential storage requires Linux systemd-creds 256+",
            ))
        }
        fn save(
            &self,
            _profile: Option<&str>,
            _server_url: &str,
            _credential: &StoredCredential,
        ) -> Result<()> {
            panic!("save must not be reached after a failed preflight");
        }
        fn load(
            &self,
            _profile: Option<&str>,
            _server_url: &str,
        ) -> Result<Option<StoredCredential>> {
            Ok(None)
        }
        fn delete(&self, _profile: Option<&str>, _server_url: &str) -> Result<bool> {
            Ok(false)
        }
        fn label(&self) -> &'static str {
            "unavailable"
        }
    }

    struct UnstartedApi {
        start_calls: std::sync::atomic::AtomicUsize,
    }

    impl DeviceApi for UnstartedApi {
        fn start_device(&self, _client_id: &str, _scopes: &[String]) -> Result<DeviceStart> {
            self.start_calls
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(DeviceStart {
                device_code: "d".repeat(64),
                user_code: "ABCD-EFGH".to_owned(),
                verification_uri: "/api/v1/auth/device/approve".to_owned(),
                expires_in: 30,
                interval: 1,
            })
        }
        fn poll_device(&self, _client_id: &str, _device_code: &str) -> Result<DevicePoll> {
            Ok(DevicePoll::Expired)
        }
    }

    #[test]
    fn missing_credential_backend_is_diagnosed_before_collecting_a_device_code() {
        let api = UnstartedApi {
            start_calls: std::sync::atomic::AtomicUsize::new(0),
        };
        let error = login(
            &target("https://music.example.test/"),
            &api,
            &PreflightFailure,
            &options(vec!["catalog.read"]),
        )
        .unwrap_err();
        assert_eq!(error.code, "CONFIG_ERROR");
        assert!(
            error.message.contains("credential storage"),
            "the error must name the real cause, not a transport failure: {error:?}"
        );
        assert_eq!(
            api.start_calls.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "no one-time device code may be requested when the store is unusable"
        );
    }

    #[test]
    fn login_refuses_plaintext_non_loopback_servers() {
        let api = FakeApi {
            polls: Mutex::new(vec![token_poll()]),
        };
        let error = login(
            &target("http://music.example.test/"),
            &api,
            &FakePersistence::new(None),
            &options(vec!["catalog.read"]),
        )
        .unwrap_err();
        assert_eq!(error.code, "CONFIG_ERROR");
    }

    #[test]
    fn denial_expiry_and_store_failure_are_explicit() {
        let api = FakeApi {
            polls: Mutex::new(vec![DevicePoll::Denied]),
        };
        let error = login(
            &target("https://music.example.test/"),
            &api,
            &FakePersistence::new(None),
            &options(vec!["catalog.read"]),
        )
        .unwrap_err();
        assert_eq!(error.code, "AUTH_DENIED");

        let api = FakeApi {
            polls: Mutex::new(vec![DevicePoll::Expired]),
        };
        let error = login(
            &target("https://music.example.test/"),
            &api,
            &FakePersistence::new(None),
            &options(vec!["catalog.read"]),
        )
        .unwrap_err();
        assert_eq!(error.code, "AUTH_EXPIRED");

        let mut persistence = FakePersistence::new(None);
        persistence.fail_save = true;
        let api = FakeApi {
            polls: Mutex::new(vec![token_poll()]),
        };
        let error = login(
            &target("http://127.0.0.1:1"),
            &api,
            &persistence,
            &options(vec!["catalog.read"]),
        )
        .unwrap_err();
        assert_eq!(error.code, "AUTH_STORE_FAILED");
    }

    #[test]
    fn status_reports_an_expired_credential_without_contacting_the_server() {
        let mut credential = StoredCredential::new(
            "https://music.example.test/".to_owned(),
            Some("home".to_owned()),
            Token::parse("0123456789abcdef0123456789abcdef").unwrap(),
            vec!["catalog.read".to_owned()],
            1,
            "melodee-cli".to_owned(),
        );
        credential.expires_at_millis = 1;
        let persistence = FakePersistence::new(Some(credential));
        let value = status(
            &target("https://music.example.test/"),
            &persistence,
            2,
            false,
        )
        .unwrap();
        assert_eq!(value["authenticated"], false);
        assert_eq!(value["expired"], true);
        assert_eq!(value["source"], "stored");
    }

    #[test]
    fn failed_remote_logout_retains_the_local_credential() {
        let credential = StoredCredential::new(
            "https://music.example.test/".to_owned(),
            Some("home".to_owned()),
            Token::parse("0123456789abcdef0123456789abcdef").unwrap(),
            vec!["catalog.read".to_owned()],
            3600,
            "melodee-cli".to_owned(),
        );
        let persistence = FakePersistence::new(Some(credential));
        let error = logout(
            &target("https://music.example.test/"),
            &persistence,
            false,
            |_| Err(CliError::transport("server unavailable")),
        )
        .unwrap_err();
        assert_eq!(error.code, "AUTH_LOGOUT_REMOTE_FAILED");
        assert!(persistence.credential.lock().unwrap().is_some());
    }

    #[test]
    fn local_only_logout_removes_only_the_local_credential() {
        let credential = StoredCredential::new(
            "https://music.example.test/".to_owned(),
            Some("home".to_owned()),
            Token::parse("0123456789abcdef0123456789abcdef").unwrap(),
            vec!["catalog.read".to_owned()],
            3600,
            "melodee-cli".to_owned(),
        );
        let persistence = FakePersistence::new(Some(credential));
        let value = logout(
            &target("https://music.example.test/"),
            &persistence,
            true,
            |_| Ok(()),
        )
        .unwrap();
        assert_eq!(value["remote_revoked"], false);
        assert_eq!(value["local_removed"], true);
        assert!(persistence.credential.lock().unwrap().is_none());
    }
}
