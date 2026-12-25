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
pub enum ContactsCommand {
    /// List enrolled email contacts and verification status.
    List,
    /// Request enrollment of an email contact (interactive session required).
    Enroll {
        #[arg(long)]
        email: String,
        #[arg(long)]
        yes: bool,
    },
    /// Verify a pending email contact using a private verification-token file (mode 0600).
    Verify {
        #[arg(long)]
        verification_token_file: PathBuf,
    },
    /// Retire an enrolled contact (interactive session required).
    Retire {
        id: String,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(clap::Args, Debug)]
pub struct ProfileSettingsUpdateArgs {
    /// Enable or disable the public profile.
    #[arg(long, value_parser = clap::value_parser!(bool))]
    pub is_public: Option<bool>,
    /// Public display name (1–200 characters).
    #[arg(long)]
    pub display_name: Option<String>,
    /// Public tagline (max 200 characters).
    #[arg(long, conflicts_with = "clear_tagline")]
    pub tagline: Option<String>,
    /// Clear the tagline (`tagline: null`).
    #[arg(long)]
    pub clear_tagline: bool,
    /// Show verified email on the public profile.
    #[arg(long, value_parser = clap::value_parser!(bool))]
    pub show_email: Option<bool>,
    /// Verified email address to show on the public profile.
    #[arg(long, conflicts_with = "clear_email")]
    pub email: Option<String>,
    /// Clear the public profile email selection.
    #[arg(long)]
    pub clear_email: bool,
    /// Public website URL (HTTP/HTTPS without credentials).
    #[arg(long, conflicts_with = "clear_website_url")]
    pub website_url: Option<String>,
    /// Clear the public website URL.
    #[arg(long)]
    pub clear_website_url: bool,
    /// Show website URL on the public profile.
    #[arg(long, value_parser = clap::value_parser!(bool))]
    pub show_website_url: Option<bool>,
    /// Confirm update.
    #[arg(long)]
    pub yes: bool,
}

#[derive(Subcommand, Debug)]
pub enum AccountCommand {
    /// Show the authenticated account profile.
    Profile {
        #[arg(long)]
        timezone: Option<String>,
    },
    /// Show account profile visibility and sharing settings.
    SettingsShow,
    /// Update account profile settings.
    SettingsUpdate(Box<ProfileSettingsUpdateArgs>),
    /// Download the authenticated account avatar to a private file.
    AvatarShow {
        #[arg(long)]
        out: PathBuf,
    },
    /// Upload a custom JPEG, PNG or WebP avatar for the authenticated account.
    AvatarUpload {
        #[arg(long)]
        file: PathBuf,
        #[arg(long)]
        content_type: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Delete the authenticated account's custom avatar.
    AvatarDelete {
        #[arg(long)]
        yes: bool,
    },
    /// View one public profile by account identifier or handle (unauthenticated).
    PublicProfile {
        identifier: String,
        #[arg(long)]
        timezone: Option<String>,
    },
    /// Download one public profile avatar to a private file (unauthenticated).
    PublicAvatar {
        identifier: String,
        #[arg(long)]
        out: PathBuf,
    },
}

#[derive(Subcommand, Debug)]
pub enum AutomationCommand {
    /// List Personal Access Tokens / automation credentials (digests and tokens are never listed).
    List,
    /// Issue a scoped Personal Access Token (PAT); writes the one-time token to --out.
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

pub fn contacts(command: &ContactsCommand, client: &ApiClient) -> Result<Outcome> {
    match command {
        ContactsCommand::List => Ok(Outcome::Report(command::call(
            client,
            "GET",
            "api/v1/auth/contacts",
            &[],
            None,
        )?)),
        ContactsCommand::Enroll { email, yes } => {
            let trimmed = email.trim();
            if trimmed.is_empty() || trimmed.len() > 320 || !trimmed.contains('@') {
                return Err(CliError::input("email must be a valid email address"));
            }
            command::confirm("enroll account contact", trimmed, *yes)?;
            Ok(Outcome::Report(command::call(
                client,
                "POST",
                "api/v1/auth/contacts",
                &[],
                Some(&json!({"email": trimmed})),
            )?))
        }
        ContactsCommand::Verify {
            verification_token_file,
        } => {
            let raw = command::read_private_text(verification_token_file, 8 * 1024)?;
            let token = raw.trim();
            if token.is_empty() {
                return Err(CliError::input("contact verification token file is empty"));
            }
            Ok(Outcome::Report(command::call(
                client,
                "POST",
                "api/v1/auth/contacts/verify",
                &[],
                Some(&json!({"token": token})),
            )?))
        }
        ContactsCommand::Retire { id, yes } => {
            command::confirm("retire account contact", id, *yes)?;
            let value = command::call(
                client,
                "DELETE",
                &format!("api/v1/auth/contacts/{}", command::public_id(id)?),
                &[],
                None,
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"retired": true, "contact_id": id})
            } else {
                value
            }))
        }
    }
}

pub fn account_command(
    command: &AccountCommand,
    authenticated_client: impl FnOnce() -> Result<ApiClient>,
    public_client: impl FnOnce() -> Result<ApiClient>,
) -> Result<Outcome> {
    match command {
        AccountCommand::Profile { timezone } => {
            let client = authenticated_client()?;
            let mut query = Vec::new();
            if let Some(tz) = timezone {
                query.push(("timezone".to_owned(), tz.clone()));
            }
            Ok(Outcome::Report(command::call(
                &client,
                "GET",
                "api/v1/profile",
                &query,
                None,
            )?))
        }
        AccountCommand::SettingsShow => {
            let client = authenticated_client()?;
            Ok(Outcome::Report(command::call(
                &client,
                "GET",
                "api/v1/profile/settings",
                &[],
                None,
            )?))
        }
        AccountCommand::SettingsUpdate(args) => {
            let mut body = serde_json::Map::new();
            if let Some(v) = args.is_public {
                body.insert("isPublic".to_owned(), json!(v));
            }
            if let Some(v) = &args.display_name {
                body.insert("displayName".to_owned(), json!(v));
            }
            if args.clear_tagline {
                body.insert("tagline".to_owned(), Value::Null);
            } else if let Some(v) = &args.tagline {
                body.insert("tagline".to_owned(), json!(v));
            }
            if let Some(v) = args.show_email {
                body.insert("showEmail".to_owned(), json!(v));
            }
            if args.clear_email {
                body.insert("email".to_owned(), Value::Null);
            } else if let Some(v) = &args.email {
                body.insert("email".to_owned(), json!(v));
            }
            if args.clear_website_url {
                body.insert("websiteUrl".to_owned(), Value::Null);
            } else if let Some(v) = &args.website_url {
                body.insert("websiteUrl".to_owned(), json!(v));
            }
            if let Some(v) = args.show_website_url {
                body.insert("showWebsiteUrl".to_owned(), json!(v));
            }
            if body.is_empty() {
                return Err(CliError::input(
                    "specify at least one profile setting field to update",
                ));
            }
            command::confirm("update profile settings", "current account", args.yes)?;
            let client = authenticated_client()?;
            Ok(Outcome::Report(command::call(
                &client,
                "PATCH",
                "api/v1/profile/settings",
                &[],
                Some(&Value::Object(body)),
            )?))
        }
        AccountCommand::AvatarShow { out } => {
            let client = authenticated_client()?;
            let response = client.admin_stream(
                "api/v1/profile/avatar",
                &[],
                "image/jpeg, image/png, image/webp",
            )?;
            command::write_stream(response, Some(out))?;
            Ok(Outcome::Report(json!({
                "path": crate::output::safe_text(&out.display().to_string()),
                "written": true
            })))
        }
        AccountCommand::AvatarUpload {
            file,
            content_type,
            yes,
        } => {
            command::confirm("upload profile avatar", "current account", *yes)?;
            let client = authenticated_client()?;
            let (ct, bytes) =
                crate::admin::prepare_cover_upload(&client, file, content_type.as_deref())?;
            let value = client
                .admin_upload("api/v1/profile/avatar", &ct, bytes)
                .map_err(command::forbidden_context)?;
            Ok(Outcome::Report(value))
        }
        AccountCommand::AvatarDelete { yes } => {
            command::confirm("delete profile avatar", "current account", *yes)?;
            let client = authenticated_client()?;
            let value = command::call(&client, "DELETE", "api/v1/profile/avatar", &[], None)?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"deleted": true})
            } else {
                value
            }))
        }
        AccountCommand::PublicProfile {
            identifier,
            timezone,
        } => {
            let client = public_client()?;
            let mut query = Vec::new();
            if let Some(tz) = timezone {
                query.push(("timezone".to_owned(), tz.clone()));
            }
            Ok(Outcome::Report(command::call(
                &client,
                "GET",
                &format!("api/v1/public/profiles/{}", command::segment(identifier)?),
                &query,
                None,
            )?))
        }
        AccountCommand::PublicAvatar { identifier, out } => {
            let client = public_client()?;
            let response = client.public_stream(
                &format!(
                    "api/v1/public/profiles/{}/avatar",
                    command::segment(identifier)?
                ),
                &[],
                "image/jpeg, image/png, image/webp",
            )?;
            command::write_stream(response, Some(out))?;
            Ok(Outcome::Report(json!({
                "identifier": identifier,
                "path": crate::output::safe_text(&out.display().to_string()),
                "written": true
            })))
        }
    }
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        })
}
