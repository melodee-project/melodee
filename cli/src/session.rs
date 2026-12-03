//! Native interactive session authentication (magic link) and rotation.
//!
//! The device grant remains a scoped, 30-day automation credential and is *not*
//! refreshable. This module implements the separate published native interactive
//! path: a magic-link confirmation returns a `NativeSession` bearer with a
//! rotation deadline, and `POST /auth/refresh` rotates it once. The CLI never
//! reads a bearer from a browser response and never asks for browser cookies.

use crate::{
    client::ApiClient,
    credentials::{Persistence, StoredCredential},
    error::{CliError, Result},
    output::safe_text,
    target::Target,
};
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::time::{SystemTime, UNIX_EPOCH};

/// Rotate this many milliseconds before the published deadline.
pub const REFRESH_SKEW_MILLIS: u64 = 60_000;

pub struct MagicLinkOptions {
    pub email: String,
    pub binding: Option<String>,
    pub link_token_file: Option<std::path::PathBuf>,
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        })
}

fn validate_email(email: &str) -> Result<()> {
    if !(3..=320).contains(&email.len())
        || email.chars().any(char::is_control)
        || !email.contains('@')
        || email.starts_with('@')
        || email.ends_with('@')
    {
        return Err(CliError::input("enter a valid email address"));
    }
    Ok(())
}

fn validate_link_token(token: &str) -> Result<()> {
    let token = token.trim();
    if token.len() != 64 || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(CliError::input(
            "the magic-link token must be the 64-hex token from the sign-in email",
        ));
    }
    Ok(())
}

/// Request a magic link and confirm it as a native client, storing the rotating
/// session in the OS credential store. The bearer is never printed.
pub fn login_magic_link(
    target: &Target,
    store: &dyn Persistence,
    api: &ApiClient,
    options: &MagicLinkOptions,
) -> Result<Value> {
    validate_email(&options.email)?;
    if target.base.scheme() == "http" && !crate::api::is_loopback(&target.base) {
        return Err(CliError::config(
            "interactive login requires HTTPS on a non-loopback server",
        ));
    }
    // Diagnose a missing/unusable OS credential store before sending a one-time
    // sign-in link or accepting a one-time token.
    store.preflight()?;
    api.request_magic_link(&options.email)?;
    eprintln!(
        "A sign-in link was requested for {}. Open it and provide its one-time 64-hex token via --link-token-file (private file) or stdin.",
        safe_text(&options.email)
    );
    let token = match &options.link_token_file {
        Some(path) => crate::command::read_private_text(path, 4 * 1024)?,
        None => {
            let stdin = io::stdin();
            let mut line = String::new();
            stdin
                .lock()
                .read_line(&mut line)
                .map_err(|_| CliError::io("cannot read the magic-link token from stdin"))?;
            line
        }
    };
    validate_link_token(&token)?;
    let session = api.confirm_magic_link(token.trim(), options.binding.as_deref())?;
    let issued = session.validate()?;
    if session.rotate_at_millis <= now_millis() || session.session_expires_at_millis <= now_millis()
    {
        return Err(CliError::contract(
            "server issued an already-expired interactive session",
        ));
    }
    let credential = StoredCredential::new_session(
        target.server_url().to_owned(),
        target.profile.clone(),
        issued,
        session.account_id.clone(),
        session.rotate_at_millis,
        session.session_expires_at_millis,
        "magic_link".to_owned(),
    );
    store.save(target.profile_name(), target.server_url(), &credential)?;
    Ok(report(target, &credential, store.label()))
}

/// Rotate the stored interactive session exactly once and persist the new
/// credential. A failure to persist is reported explicitly because the previous
/// credential has already been consumed by the server.
pub fn refresh(
    target: &Target,
    store: &dyn Persistence,
    credential: &StoredCredential,
    timeout_secs: u64,
) -> Result<StoredCredential> {
    if !credential.is_session() {
        return Err(CliError::config(
            "the stored credential is a scoped automation credential; the device grant is not refreshable, re-run `melodee auth login`",
        ));
    }
    if credential.is_expired() {
        return Err(CliError::new(
            "AUTH_EXPIRED",
            6,
            "the interactive session has reached its absolute expiry; run `melodee auth login --method magic-link`",
        ));
    }
    let api = ApiClient::new(target.base.clone(), None, timeout_secs)?;
    let refreshed = api.refresh_session(&credential.token()?)?;
    if let Some(account_id) = &refreshed.account_id
        && credential.account_id.as_deref() != Some(account_id)
    {
        return Err(CliError::contract(
            "the refreshed credential belongs to a different account",
        ));
    }
    let token = refreshed.validate()?;
    let mut updated = credential.clone();
    updated.rotate(
        token,
        refreshed.rotate_at_millis,
        refreshed.session_expires_at_millis,
    );
    if let Err(error) = store.save(target.profile_name(), target.server_url(), &updated) {
        return Err(CliError::new(
            "AUTH_REFRESH_NOT_PERSISTED",
            3,
            format!(
                "the session rotated on the server but the new credential could not be stored ({}); run `melodee auth login --method magic-link`",
                error.message
            ),
        ));
    }
    Ok(updated)
}

/// Rotate when the session is inside the safety window.
pub fn refresh_if_needed(
    target: &Target,
    store: &dyn Persistence,
    credential: StoredCredential,
    timeout_secs: u64,
) -> Result<StoredCredential> {
    if credential.needs_refresh(now_millis(), REFRESH_SKEW_MILLIS) {
        refresh(target, store, &credential, timeout_secs)
    } else {
        Ok(credential)
    }
}

/// End an interactive session through the published logout route and remove the
/// local credential. If the server already considers it invalid the local copy is
/// still removed.
pub fn logout_session(
    target: &Target,
    store: &dyn Persistence,
    credential: &StoredCredential,
    timeout_secs: u64,
) -> Result<Value> {
    let api = ApiClient::new(target.base.clone(), Some(credential.token()?), timeout_secs)?;
    match api.logout_session() {
        Ok(()) => {
            store.delete(target.profile_name(), target.server_url())?;
            Ok(json!({
                "remote_revoked": true,
                "local_removed": true,
                "credential_type": "session",
                "server_url": target.server_url(),
                "profile": target.profile_name(),
                "storage": store.label()
            }))
        }
        Err(error)
            if matches!(
                error.server_code.as_deref(),
                Some("unauthenticated" | "not_found")
            ) =>
        {
            store.delete(target.profile_name(), target.server_url())?;
            Ok(json!({
                "remote_revoked": false,
                "local_removed": true,
                "already_invalid": true,
                "credential_type": "session",
                "server_url": target.server_url(),
                "profile": target.profile_name(),
                "storage": store.label()
            }))
        }
        Err(error) => Err(CliError::new(
            "AUTH_LOGOUT_REMOTE_FAILED",
            6,
            format!(
                "server session logout failed ({}); the local credential was retained or retry with --local-only",
                error.server_code.unwrap_or(error.code)
            ),
        )),
    }
}

pub fn report(target: &Target, credential: &StoredCredential, storage: &str) -> Value {
    json!({
        "authenticated": true,
        "source": "stored",
        "credential_type": "session",
        "server_url": target.server_url(),
        "profile": target.profile_name(),
        "account_id": credential.account_id,
        "method": credential.client_id,
        "issued_at_millis": credential.issued_at_millis,
        "rotate_at_millis": credential.rotate_at_millis,
        "session_expires_at_millis": credential.session_expires_at_millis,
        "storage": storage
    })
}
