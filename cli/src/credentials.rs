//! Secure persistent credential storage for C4.
//!
//! Linux uses `systemd-creds --user` (systemd 256+), which encrypts the
//! credential with the user-scoped host/TPM key. Nothing plaintext is written to
//! disk and there is no silent plaintext fallback. If the OS store is
//! unavailable the command fails with actionable guidance; environment and
//! private token-file workflows remain available for automation.

use crate::{
    error::{CliError, Result},
    token::Token,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

const SCHEMA_VERSION: u32 = 2;
const FILE_LIMIT: u64 = 64 * 1024;

/// Credential family. The device grant issues a scoped automation credential;
/// magic-link sign-in issues a rotating native interactive session.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CredentialKind {
    /// Scoped, non-refreshable automation credential (device grant).
    #[default]
    Automation,
    /// Rotating interactive native session (magic link / bootstrap).
    Session,
}

/// One stored CLI credential. It intentionally has no `Debug` implementation:
/// the token field must never reach a log or diagnostic.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoredCredential {
    pub schema_version: u32,
    pub server_url: String,
    pub profile: Option<String>,
    pub token: String,
    pub scopes: Vec<String>,
    pub expires_at_millis: u64,
    pub issued_at_millis: u64,
    pub client_id: String,
    #[serde(default)]
    pub kind: CredentialKind,
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default)]
    pub rotate_at_millis: Option<u64>,
    #[serde(default)]
    pub session_expires_at_millis: Option<u64>,
}

impl StoredCredential {
    pub fn new(
        server_url: String,
        profile: Option<String>,
        token: Token,
        scopes: Vec<String>,
        expires_in_secs: u64,
        client_id: String,
    ) -> Self {
        let now = now_millis();
        Self {
            schema_version: SCHEMA_VERSION,
            server_url,
            profile,
            token: token.expose().to_owned(),
            scopes,
            expires_at_millis: now.saturating_add(expires_in_secs.saturating_mul(1_000)),
            issued_at_millis: now,
            client_id,
            kind: CredentialKind::Automation,
            account_id: None,
            rotate_at_millis: None,
            session_expires_at_millis: None,
        }
    }

    /// Create a rotating interactive native session credential.
    pub fn new_session(
        server_url: String,
        profile: Option<String>,
        token: Token,
        account_id: String,
        rotate_at_millis: u64,
        session_expires_at_millis: u64,
        method: String,
    ) -> Self {
        let now = now_millis();
        Self {
            schema_version: SCHEMA_VERSION,
            server_url,
            profile,
            token: token.expose().to_owned(),
            scopes: Vec::new(),
            expires_at_millis: rotate_at_millis,
            issued_at_millis: now,
            client_id: method,
            kind: CredentialKind::Session,
            account_id: Some(account_id),
            rotate_at_millis: Some(rotate_at_millis),
            session_expires_at_millis: Some(session_expires_at_millis),
        }
    }

    pub fn is_session(&self) -> bool {
        self.kind == CredentialKind::Session
    }

    /// Absolute expiry for this credential family.
    pub fn absolute_expiry_millis(&self) -> u64 {
        if self.is_session() {
            self.session_expires_at_millis
                .unwrap_or(self.expires_at_millis)
        } else {
            self.expires_at_millis
        }
    }

    /// Whether an interactive session should be rotated before the deadline.
    pub fn needs_refresh(&self, now_millis: u64, skew_millis: u64) -> bool {
        self.is_session()
            && self
                .rotate_at_millis
                .is_some_and(|rotate| rotate <= now_millis.saturating_add(skew_millis))
    }

    /// Record a rotated native session token and deadlines.
    pub fn rotate(&mut self, token: Token, rotate_at_millis: u64, session_expires_at_millis: u64) {
        self.token = token.expose().to_owned();
        self.expires_at_millis = rotate_at_millis;
        self.rotate_at_millis = Some(rotate_at_millis);
        self.session_expires_at_millis = Some(session_expires_at_millis);
    }

    pub fn token(&self) -> Result<Token> {
        Token::parse(&self.token)
    }

    pub fn is_expired(&self) -> bool {
        self.absolute_expiry_millis() <= now_millis()
    }

    fn validate(&self, server_url: &str, profile: Option<&str>) -> Result<()> {
        if !matches!(self.schema_version, 1 | SCHEMA_VERSION) {
            return Err(CliError::config("stored credential schema is unsupported"));
        }
        if self.is_session()
            && (self.account_id.is_none()
                || self.rotate_at_millis.is_none()
                || self.session_expires_at_millis.is_none())
        {
            return Err(CliError::config(
                "stored interactive session is missing its rotation metadata",
            ));
        }
        if self.server_url != server_url || self.profile.as_deref() != profile {
            return Err(CliError::config(
                "stored credential belongs to a different server or profile",
            ));
        }
        Token::parse(&self.token)?;
        Ok(())
    }
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        })
}

fn sha256_hex(value: &str) -> String {
    format!("{:x}", Sha256::digest(value.as_bytes()))
}

fn storage_root() -> Result<PathBuf> {
    if let Some(state) = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
    {
        return Ok(state.join("melodee/cli-credentials"));
    }
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| CliError::config("set HOME or an absolute XDG_STATE_HOME"))?;
    Ok(home.join(".local/state/melodee/cli-credentials"))
}

fn key(profile: Option<&str>, server_url: &str) -> String {
    sha256_hex(&format!("{}\n{}", profile.unwrap_or("@server"), server_url))
}

fn ensure_private_directory(path: &Path) -> Result<()> {
    fs::create_dir_all(path).map_err(|_| CliError::config("cannot create credential directory"))?;
    let metadata = fs::symlink_metadata(path)
        .map_err(|_| CliError::config("cannot inspect credential directory"))?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(CliError::config(
            "credential directory must be a real directory, not a symlink",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            fs::set_permissions(path, fs::Permissions::from_mode(0o700))
                .map_err(|_| CliError::config("cannot protect credential directory"))?;
        }
    }
    Ok(())
}

trait Backend {
    fn label(&self) -> &'static str;
    /// Prove the backend can actually protect a credential before one is
    /// collected. The default is a no-op for in-memory/test backends.
    fn preflight(&self) -> Result<()> {
        Ok(())
    }
    fn encrypt(&self, name: &str, plaintext: &[u8], output: &Path) -> Result<()>;
    fn decrypt(&self, name: &str, input: &Path) -> Result<Vec<u8>>;
}

/// Parse the major version from `systemd-creds --version` output.
///
/// The command prints e.g. `systemd 256 (256.5-2)` on stderr/stdout depending on
/// the build; only the first integer after the tool name is relevant.
fn parse_systemd_major(output: &str) -> Option<u32> {
    let mut words = output.split_whitespace();
    if words.next()? != "systemd" {
        return None;
    }
    words.next()?.parse().ok()
}

/// Minimum `systemd-creds` version supporting the user-scoped encrypted store.
const MIN_SYSTEMD_CREDS_MAJOR: u32 = 256;

struct SystemdCreds;

#[cfg(target_os = "linux")]
impl Backend for SystemdCreds {
    fn label(&self) -> &'static str {
        "systemd-creds/user"
    }

    fn preflight(&self) -> Result<()> {
        let output = Command::new("systemd-creds")
            .arg("--version")
            .output()
            .map_err(|_| {
                CliError::config(
                    "interactive credential storage requires Linux systemd-creds 256+; it is not installed. \
                     The packaged CLI container is automation-only: use --token-file or MELODEE_AUTOMATION_TOKEN, \
                     or run the native Linux binary for interactive login. Plaintext fallback is disabled.",
                )
            })?;
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let Some(major) = parse_systemd_major(&text) else {
            return Err(CliError::config(
                "cannot determine the installed systemd-creds version; interactive credential storage requires systemd 256+",
            ));
        };
        if output.status.code().is_none() || major < MIN_SYSTEMD_CREDS_MAJOR {
            return Err(CliError::config(format!(
                "interactive credential storage requires Linux systemd-creds {MIN_SYSTEMD_CREDS_MAJOR}+; installed version is {major}"
            )));
        }
        // Prove a real encrypt/decrypt round trip before the operator completes
        // a one-time device or magic-link approval. A version string alone does
        // not prove the user-scoped host key is usable.
        let probe = env::temp_dir().join(format!(
            "melodee-cli-credential-probe-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        let result = self
            .encrypt(
                "melodee-cli-preflight",
                b"melodee-credential-preflight",
                &probe,
            )
            .and_then(|()| self.decrypt("melodee-cli-preflight", &probe))
            .and_then(|plaintext| {
                if plaintext == b"melodee-credential-preflight" {
                    Ok(())
                } else {
                    Err(CliError::config(
                        "the OS credential store returned different plaintext during preflight",
                    ))
                }
            });
        let _ = fs::remove_file(&probe);
        result.map_err(|_| {
            CliError::config(
                "the Linux user-scoped systemd-creds store is not usable in this session; interactive login is not supported here. \
                 Use --token-file/MELODEE_AUTOMATION_TOKEN automation, or run the native binary in a systemd user session.",
            )
        })
    }

    fn encrypt(&self, name: &str, plaintext: &[u8], output: &Path) -> Result<()> {
        let mut child = Command::new("systemd-creds")
            .args(["encrypt", "--user", "--name"])
            .arg(name)
            .arg("-")
            .arg(output)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| {
                CliError::config(
                    "C4 login requires systemd-creds 256+; plaintext fallback is disabled",
                )
            })?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| CliError::config("cannot open systemd-creds input"))?;
        stdin
            .write_all(plaintext)
            .map_err(|_| CliError::config("cannot write credential to the OS store"))?;
        drop(stdin);
        let output = child
            .wait_with_output()
            .map_err(|_| CliError::config("cannot finish OS credential encryption"))?;
        if !output.status.success() {
            return Err(CliError::config(
                "systemd-creds could not encrypt the credential; Linux systemd 256+ is required",
            ));
        }
        Ok(())
    }

    fn decrypt(&self, name: &str, input: &Path) -> Result<Vec<u8>> {
        let output = Command::new("systemd-creds")
            .args(["decrypt", "--user", "--name"])
            .arg(name)
            .arg(input)
            .arg("-")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .map_err(|_| CliError::config("C4 credential storage is unavailable"))?;
        if !output.status.success() {
            return Err(CliError::config(
                "cannot decrypt the stored credential with the OS store",
            ));
        }
        Ok(output.stdout)
    }
}

#[cfg(not(target_os = "linux"))]
impl Backend for SystemdCreds {
    fn label(&self) -> &'static str {
        "unsupported"
    }
    fn preflight(&self) -> Result<()> {
        Err(CliError::config(
            "secure interactive credential storage is supported on Linux (systemd-creds 256+) only; \
             use --token-file or MELODEE_AUTOMATION_TOKEN automation on this platform. Plaintext fallback is disabled.",
        ))
    }
    fn encrypt(&self, _name: &str, _plaintext: &[u8], _output: &Path) -> Result<()> {
        Err(CliError::config(
            "C4 credential storage is currently supported on Linux with systemd-creds 256+",
        ))
    }
    fn decrypt(&self, _name: &str, _input: &Path) -> Result<Vec<u8>> {
        Err(CliError::config(
            "C4 credential storage is currently supported on Linux with systemd-creds 256+",
        ))
    }
}

/// Credential persistence boundary used by the auth flow and testable without
/// an OS keyring.
pub trait Persistence {
    /// Verify the backing store can protect a credential before one is collected.
    fn preflight(&self) -> Result<()> {
        Ok(())
    }
    fn save(
        &self,
        profile: Option<&str>,
        server_url: &str,
        credential: &StoredCredential,
    ) -> Result<()>;
    fn load(&self, profile: Option<&str>, server_url: &str) -> Result<Option<StoredCredential>>;
    fn delete(&self, profile: Option<&str>, server_url: &str) -> Result<bool>;
    fn label(&self) -> &'static str;
}

/// Credential store rooted at a directory and backed by the OS store.
pub struct Store {
    root: PathBuf,
    backend: Box<dyn Backend>,
}

impl Store {
    pub fn system() -> Result<Self> {
        let root = storage_root()?;
        Ok(Self {
            root,
            backend: Box::new(SystemdCreds),
        })
    }

    pub fn label(&self) -> &'static str {
        self.backend.label()
    }

    /// Verify the OS store is present, version-compatible and actually usable.
    pub fn preflight(&self) -> Result<()> {
        self.backend.preflight()
    }

    pub fn path(&self, profile: Option<&str>, server_url: &str) -> PathBuf {
        self.root.join(format!("{}.cred", key(profile, server_url)))
    }

    fn name(profile: Option<&str>, server_url: &str) -> String {
        format!("melodee-cli-{}", &key(profile, server_url)[..32])
    }

    pub fn save(
        &self,
        profile: Option<&str>,
        server_url: &str,
        credential: &StoredCredential,
    ) -> Result<()> {
        ensure_private_directory(&self.root)?;
        let plaintext = serde_json::to_vec(credential)
            .map_err(|_| CliError::config("cannot serialize credential"))?;
        let target = self.path(profile, server_url);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let temporary = self.root.join(format!(
            ".{}.tmp-{}-{nonce}",
            &key(profile, server_url)[..16],
            std::process::id()
        ));
        let _ = fs::remove_file(&temporary);
        let result = self
            .backend
            .encrypt(&Self::name(profile, server_url), &plaintext, &temporary);
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
            return result;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600))
                .map_err(|_| CliError::config("cannot protect stored credential"))?;
        }
        let metadata = fs::symlink_metadata(&temporary)
            .map_err(|_| CliError::config("OS credential store produced no ciphertext"))?;
        if !metadata.is_file() || metadata.len() > FILE_LIMIT {
            let _ = fs::remove_file(&temporary);
            return Err(CliError::config(
                "OS credential store returned invalid ciphertext",
            ));
        }
        fs::rename(&temporary, &target)
            .map_err(|_| CliError::config("cannot install stored credential"))?;
        Ok(())
    }

    pub fn load(
        &self,
        profile: Option<&str>,
        server_url: &str,
    ) -> Result<Option<StoredCredential>> {
        let path = self.path(profile, server_url);
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(CliError::config("cannot access stored credential")),
            Ok(metadata) => {
                if !metadata.is_file() || metadata.len() > FILE_LIMIT {
                    return Err(CliError::config("stored credential is not a regular file"));
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if metadata.permissions().mode() & 0o077 != 0 {
                        return Err(CliError::config("stored credential is not private"));
                    }
                }
            }
        }
        let plaintext = self
            .backend
            .decrypt(&Self::name(profile, server_url), &path)?;
        if plaintext.len() as u64 > FILE_LIMIT {
            return Err(CliError::config("stored credential is too large"));
        }
        let credential: StoredCredential = serde_json::from_slice(&plaintext)
            .map_err(|_| CliError::config("stored credential is malformed"))?;
        credential.validate(server_url, profile)?;
        Ok(Some(credential))
    }

    pub fn delete(&self, profile: Option<&str>, server_url: &str) -> Result<bool> {
        let path = self.path(profile, server_url);
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(_) => Err(CliError::config("cannot access stored credential")),
            Ok(metadata) if !metadata.is_file() => {
                Err(CliError::config("stored credential is not a regular file"))
            }
            Ok(_) => {
                fs::remove_file(&path)
                    .map_err(|_| CliError::config("cannot remove stored credential"))?;
                Ok(true)
            }
        }
    }
}

impl Persistence for Store {
    fn preflight(&self) -> Result<()> {
        Store::preflight(self)
    }

    fn save(
        &self,
        profile: Option<&str>,
        server_url: &str,
        credential: &StoredCredential,
    ) -> Result<()> {
        Store::save(self, profile, server_url, credential)
    }

    fn load(&self, profile: Option<&str>, server_url: &str) -> Result<Option<StoredCredential>> {
        Store::load(self, profile, server_url)
    }

    fn delete(&self, profile: Option<&str>, server_url: &str) -> Result<bool> {
        Store::delete(self, profile, server_url)
    }

    fn label(&self) -> &'static str {
        Store::label(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake;

    impl Backend for Fake {
        fn label(&self) -> &'static str {
            "fake"
        }
        fn encrypt(&self, _name: &str, plaintext: &[u8], output: &Path) -> Result<()> {
            fs::write(
                output,
                format!("ENC:{}", String::from_utf8_lossy(plaintext)),
            )
            .map_err(|_| CliError::config("fake write"))
        }
        fn decrypt(&self, _name: &str, input: &Path) -> Result<Vec<u8>> {
            let bytes = fs::read(input).map_err(|_| CliError::config("fake read"))?;
            let text = String::from_utf8(bytes).map_err(|_| CliError::config("fake utf8"))?;
            Ok(text.trim_start_matches("ENC:").as_bytes().to_vec())
        }
    }

    fn store(root: &Path) -> Store {
        Store {
            root: root.to_owned(),
            backend: Box::new(Fake),
        }
    }

    #[test]
    fn credentials_round_trip_with_profile_and_server_binding() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(&dir.path().join("credentials"));
        let server = "https://music.example.test/";
        let credential = StoredCredential::new(
            server.to_owned(),
            Some("home".to_owned()),
            Token::parse("0123456789abcdef0123456789abcdef").unwrap(),
            vec!["catalog.read".to_owned()],
            3600,
            "melodee-cli".to_owned(),
        );
        store.save(Some("home"), server, &credential).unwrap();
        let loaded = store.load(Some("home"), server).unwrap().unwrap();
        assert_eq!(loaded.token().unwrap().expose(), credential.token);
        assert_eq!(loaded.scopes, ["catalog.read"]);
        assert!(store.load(Some("other"), server).unwrap().is_none());
        assert!(
            store
                .load(Some("home"), "https://other.test/")
                .unwrap()
                .is_none()
        );
        assert!(store.delete(Some("home"), server).unwrap());
        assert!(!store.delete(Some("home"), server).unwrap());
    }

    #[test]
    fn stored_metadata_must_match_the_target() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let server = "https://music.example.test/";
        let credential = StoredCredential::new(
            "https://other.test/".to_owned(),
            Some("home".to_owned()),
            Token::parse("0123456789abcdef0123456789abcdef").unwrap(),
            vec!["catalog.read".to_owned()],
            3600,
            "melodee-cli".to_owned(),
        );
        assert!(
            store
                .save(Some("home"), server, &credential)
                .and_then(|()| store.load(Some("home"), server))
                .is_err()
        );
    }

    #[test]
    #[ignore = "requires Linux systemd-creds 256+; exercised by the C4 live harness"]
    fn systemd_creds_round_trip_keeps_the_token_out_of_plaintext() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store {
            root: dir.path().to_path_buf(),
            backend: Box::new(SystemdCreds),
        };
        let server = "https://music.example.test/";
        let token = "deadbeefdeadbeefdeadbeefdeadbeef";
        let credential = StoredCredential::new(
            server.to_owned(),
            Some("home".to_owned()),
            Token::parse(token).unwrap(),
            vec!["catalog.read".to_owned()],
            3600,
            "melodee-cli".to_owned(),
        );
        store.save(Some("home"), server, &credential).unwrap();
        let path = store.path(Some("home"), server);
        let ciphertext = fs::read(&path).unwrap();
        assert!(!String::from_utf8_lossy(&ciphertext).contains(token));
        assert_eq!(
            store.load(Some("home"), server).unwrap().unwrap().token,
            token
        );
        assert!(store.delete(Some("home"), server).unwrap());
    }

    #[test]
    fn systemd_version_parsing_requires_the_supported_major() {
        assert_eq!(parse_systemd_major("systemd 262 (262.2-1.fc45)"), Some(262));
        assert_eq!(parse_systemd_major("systemd 256"), Some(256));
        assert_eq!(parse_systemd_major("systemd 255 (255.4-1)"), Some(255));
        assert_eq!(parse_systemd_major("not-systemd 262"), None);
        assert_eq!(parse_systemd_major("garbage"), None);
    }

    #[test]
    #[ignore = "requires Linux systemd-creds 256+ and a usable user session; run explicitly for C4 evidence"]
    fn systemd_store_preflight_proves_a_real_round_trip() {
        let store = Store::system().expect("store root");
        store.preflight().expect("systemd-creds preflight");
        assert_eq!(store.label(), "systemd-creds/user");
    }

    #[test]
    fn keys_are_stable_and_profile_scoped() {
        assert_eq!(
            key(Some("home"), "https://a/"),
            key(Some("home"), "https://a/")
        );
        assert_ne!(
            key(Some("home"), "https://a/"),
            key(Some("work"), "https://a/")
        );
        assert_ne!(key(None, "https://a/"), key(None, "https://b/"));
    }
}
