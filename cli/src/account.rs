//! Supported account-security and credential-management commands.
//!
//! These operations are published for an interactive native session (magic-link
//! login). Automation credentials are deliberately refused by the API for
//! session, passkey, identity, notification-subscription, automation-token
//! management and compatibility-credential management. One-time secrets are
//! written only to a private `--out` file, never to stdout or process arguments.

use crate::{
    client::ApiClient,
    command::{self, Outcome},
    credentials::{Persistence, StoredCredential},
    error::{CliError, Result},
    output::Output,
    target::Target,
};
use clap::Subcommand;
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

const AUTOMATION_SCOPES: &[&str] = crate::generated::operations::AUTOMATION_SCOPES;

#[derive(Subcommand, Debug)]
pub enum SessionsCommand {
    /// List interactive sessions/devices; never exposes credentials.
    List,
    /// Revoke one session by public id.
    Revoke {
        id: String,
        #[arg(long)]
        yes: bool,
    },
    /// Revoke every other session family for this account.
    RevokeOthers {
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum IdentitiesCommand {
    /// List linked external identities.
    List,
    /// Unlink one identity (recent authentication required).
    Unlink {
        id: String,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum PasskeysCommand {
    /// List browser-safe passkey metadata.
    List,
    /// Revoke one passkey (recent authentication required).
    Revoke {
        id: String,
        #[arg(long)]
        yes: bool,
    },
    /// Change a passkey's display label.
    Label {
        id: String,
        #[arg(long)]
        label: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum AutomationCommand {
    /// List automation credentials (digests and tokens are never listed).
    List,
    /// Issue a scoped automation credential; writes the one-time token to --out.
    Issue {
        #[arg(long)]
        name: String,
        #[arg(long)]
        purpose: String,
        /// Requested scopes; repeat or comma-separate.
        #[arg(long = "scope", value_delimiter = ',')]
        scopes: Vec<String>,
        /// Lifetime in days, 1–366 (server maximum).
        #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u64).range(1..=366))]
        expires_in_days: u64,
        /// Private file that receives the one-time token document (mode 0600).
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        yes: bool,
    },
    /// Revoke one automation credential.
    Revoke {
        id: String,
        #[arg(long)]
        yes: bool,
    },
    /// Revoke the automation credential currently in use.
    RevokeSelf,
}

#[derive(Subcommand, Debug)]
pub enum CompatibilityCommand {
    /// List compatibility credentials (secrets are never listed).
    List {
        #[arg(long, value_parser = ["subsonic", "jellyfin"])]
        protocol: Option<String>,
    },
    /// Create a per-device compatibility credential; writes its secret to --out.
    Create {
        #[arg(long, value_parser = ["subsonic", "jellyfin"])]
        protocol: String,
        #[arg(long)]
        label: String,
        /// Private file that receives the one-time secret document (mode 0600).
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        yes: bool,
    },
    /// Revoke one compatibility credential immediately.
    Revoke {
        id: String,
        #[arg(long)]
        yes: bool,
    },
}

pub fn methods(client: &ApiClient) -> Result<Value> {
    Ok(Value::Object(
        client
            .auth_capabilities()?
            .as_object()
            .cloned()
            .unwrap_or_default(),
    ))
}

pub fn sessions(command: &SessionsCommand, client: &ApiClient) -> Result<Outcome> {
    match command {
        SessionsCommand::List => Ok(Outcome::Report(command::call(
            client,
            "GET",
            "api/v1/auth/sessions",
            &[],
            None,
        )?)),
        SessionsCommand::Revoke { id, yes } => {
            command::confirm("revoke interactive session", id, *yes)?;
            let value = command::call(
                client,
                "DELETE",
                &format!("api/v1/auth/sessions/{}", command::public_id(id)?),
                &[],
                None,
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"revoked": true, "session_id": id})
            } else {
                value
            }))
        }
        SessionsCommand::RevokeOthers { yes } => {
            command::confirm("revoke every other session", "this account", *yes)?;
            let value = command::call(client, "DELETE", "api/v1/auth/sessions", &[], None)?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"revoked": true})
            } else {
                value
            }))
        }
    }
}

pub fn identities(command: &IdentitiesCommand, client: &ApiClient) -> Result<Outcome> {
    match command {
        IdentitiesCommand::List => Ok(Outcome::Report(command::call(
            client,
            "GET",
            "api/v1/auth/identities",
            &[],
            None,
        )?)),
        IdentitiesCommand::Unlink { id, yes } => {
            command::confirm("unlink external identity", id, *yes)?;
            let value = command::call(
                client,
                "DELETE",
                &format!("api/v1/auth/identities/{}", command::public_id(id)?),
                &[],
                None,
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"unlinked": true, "identity_id": id})
            } else {
                value
            }))
        }
    }
}

pub fn passkeys(command: &PasskeysCommand, client: &ApiClient) -> Result<Outcome> {
    match command {
        PasskeysCommand::List => Ok(Outcome::Report(command::call(
            client,
            "GET",
            "api/v1/auth/passkeys",
            &[],
            None,
        )?)),
        PasskeysCommand::Revoke { id, yes } => {
            command::confirm("revoke passkey", id, *yes)?;
            let value = command::call(
                client,
                "DELETE",
                &format!("api/v1/auth/passkeys/{}", command::public_id(id)?),
                &[],
                None,
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"revoked": true, "passkey_id": id})
            } else {
                value
            }))
        }
        PasskeysCommand::Label { id, label } => {
            if label.trim().is_empty() || label.chars().count() > 100 {
                return Err(CliError::input("passkey label must be 1–100 characters"));
            }
            let value = command::call(
                client,
                "PUT",
                &format!("api/v1/auth/passkeys/{}", command::public_id(id)?),
                &[],
                Some(&json!({"label": label})),
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"updated": true, "passkey_id": id, "label": label})
            } else {
                value
            }))
        }
    }
}

pub fn automation(command: &AutomationCommand, client: &ApiClient) -> Result<Outcome> {
    match command {
        AutomationCommand::List => Ok(Outcome::Report(command::call(
            client,
            "GET",
            "api/v1/auth/automation-tokens",
            &[],
            None,
        )?)),
        AutomationCommand::Issue {
            name,
            purpose,
            scopes,
            expires_in_days,
            out,
            yes,
        } => {
            if name.trim().is_empty() || name.len() > 100 {
                return Err(CliError::input("name must be 1–100 characters"));
            }
            if purpose.trim().is_empty() || purpose.len() > 500 {
                return Err(CliError::input("purpose must be 1–500 characters"));
            }
            if scopes.is_empty() {
                return Err(CliError::input(
                    "request at least one scope; the credential is unusable without one",
                ));
            }
            for scope in scopes {
                if !AUTOMATION_SCOPES.contains(&scope.as_str()) {
                    return Err(CliError::input(format!(
                        "unsupported scope {scope:?}; allowed: {}",
                        AUTOMATION_SCOPES.join(", ")
                    )));
                }
            }
            command::confirm("issue automation credential", name, *yes)?;
            let expires_at =
                now_millis().saturating_add(expires_in_days.saturating_mul(24 * 60 * 60 * 1_000));
            let body = json!({
                "name": name,
                "purpose": purpose,
                "expiresAtMillis": expires_at,
                "scopes": scopes
            });
            let value = command::call(
                client,
                "POST",
                "api/v1/auth/automation-tokens",
                &[],
                Some(&body),
            )?;
            command::write_value_file(out, &value, Output::Json)?;
            eprintln!(
                "automation token written to the private output file; it is returned exactly once"
            );
            let mut report = value;
            if let Some(object) = report.as_object_mut() {
                object.remove("token");
                object.insert(
                    "token_written_to".to_owned(),
                    json!(out.display().to_string()),
                );
            }
            Ok(Outcome::Report(report))
        }
        AutomationCommand::Revoke { id, yes } => {
            command::confirm("revoke automation credential", id, *yes)?;
            let value = command::call(
                client,
                "DELETE",
                &format!("api/v1/auth/automation-tokens/{}", command::public_id(id)?),
                &[],
                None,
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"revoked": true, "token_id": id})
            } else {
                value
            }))
        }
        AutomationCommand::RevokeSelf => {
            let value = command::call(
                client,
                "DELETE",
                "api/v1/auth/automation-tokens/self",
                &[],
                None,
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"revoked": true, "self": true})
            } else {
                value
            }))
        }
    }
}

pub fn compatibility(command: &CompatibilityCommand, client: &ApiClient) -> Result<Outcome> {
    match command {
        CompatibilityCommand::List { protocol } => {
            let query = protocol
                .iter()
                .map(|protocol| ("protocol".to_owned(), protocol.clone()))
                .collect::<Vec<_>>();
            Ok(Outcome::Report(command::call(
                client,
                "GET",
                "api/v1/auth/compatibility-credentials",
                &query,
                None,
            )?))
        }
        CompatibilityCommand::Create {
            protocol,
            label,
            out,
            yes,
        } => {
            if label.trim().is_empty() || label.chars().count() > 100 {
                return Err(CliError::input("label must be 1–100 characters"));
            }
            command::confirm(
                "create compatibility credential",
                &format!("{protocol} {label}"),
                *yes,
            )?;
            let value = command::call(
                client,
                "POST",
                "api/v1/auth/compatibility-credentials",
                &[],
                Some(&json!({"protocol": protocol, "label": label})),
            )?;
            command::write_value_file(out, &value, Output::Json)?;
            eprintln!(
                "compatibility secret written to the private output file; it is returned exactly once"
            );
            let mut report = value;
            if let Some(object) = report.as_object_mut() {
                object.remove("secret");
                object.insert(
                    "secret_written_to".to_owned(),
                    json!(out.display().to_string()),
                );
            }
            Ok(Outcome::Report(report))
        }
        CompatibilityCommand::Revoke { id, yes } => {
            command::confirm("revoke compatibility credential", id, *yes)?;
            let value = command::call(
                client,
                "DELETE",
                &format!(
                    "api/v1/auth/compatibility-credentials/{}",
                    command::public_id(id)?
                ),
                &[],
                None,
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"revoked": true, "credential_id": id})
            } else {
                value
            }))
        }
    }
}

/// Complete installation bootstrap with the one-time 64-hex code from the local
/// server command. The native response is stored as an interactive session.
pub fn bootstrap(
    target: &Target,
    store: &dyn Persistence,
    code_file: &std::path::Path,
    timeout_secs: u64,
) -> Result<Value> {
    let code = command::read_private_text(code_file, 4 * 1024)?;
    let code = code.trim();
    if code.len() != 64 || !code.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(CliError::input(
            "bootstrap code file must contain exactly the 64-hex code",
        ));
    }
    if target.base.scheme() == "http" && !crate::api::is_loopback(&target.base) {
        return Err(CliError::config(
            "bootstrap requires HTTPS on a non-loopback server",
        ));
    }
    let unauth = ApiClient::new(target.base.clone(), None, timeout_secs)?;
    let value = crate::command::call(
        &unauth,
        "POST",
        "api/v1/auth/bootstrap",
        &[],
        Some(&json!({"code": code})),
    )?;
    let session: crate::client::NativeSession = serde_json::from_value(value)
        .map_err(|_| CliError::contract("bootstrap did not return a native session"))?;
    let token = session.validate()?;
    if session.account_id.is_empty() {
        return Err(CliError::contract("bootstrap response has no account id"));
    }
    let credential = StoredCredential::new_session(
        target.server_url().to_owned(),
        target.profile.clone(),
        token,
        session.account_id.clone(),
        session.rotate_at_millis,
        session.session_expires_at_millis,
        "bootstrap".to_owned(),
    );
    store.save(target.profile_name(), target.server_url(), &credential)?;
    Ok(crate::session::report(target, &credential, store.label()))
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        })
}
