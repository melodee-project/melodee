//! Explicit, bounded, revocable public sharing.
//!
//! Tokens are bearer-like capability secrets. The CLI never prints a share
//! token to stdout or puts it in a process argument: creation writes the
//! one-time token to a private `--out` file and recipient commands read it from
//! a private `--token-file`.

use crate::{
    client::ApiClient,
    command::{self, Outcome},
    error::{CliError, Result},
    output::Output,
};
use clap::Subcommand;
use serde_json::json;
use std::path::PathBuf;

#[derive(Subcommand, Debug)]
pub enum Command {
    /// List the caller's shares. Tokens are never listed.
    List {
        #[arg(long)]
        limit: Option<u32>,
    },
    /// Create a share and write its one-time token to a private file.
    Create {
        #[arg(long, value_parser = ["playlist", "release", "track"])]
        target_kind: String,
        #[arg(long)]
        target_id: String,
        /// Lifetime in days, 1–365 (server default 30).
        #[arg(long)]
        expires_in_days: Option<u32>,
        /// Maximum metadata opens, 1–100000.
        #[arg(long)]
        max_uses: Option<u32>,
        /// Private file that receives the one-time token document (mode 0600).
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        yes: bool,
    },
    /// Revoke one share immediately.
    Revoke {
        id: String,
        #[arg(long)]
        yes: bool,
    },
    /// Recipient view of a shared playlist, Release or Track (unauthenticated).
    View {
        /// Private file containing the recipient token.
        #[arg(long)]
        token_file: PathBuf,
        #[arg(long)]
        limit: Option<u32>,
        /// Opaque cursor from the previous page's `nextCursor`.
        #[arg(long)]
        cursor: Option<String>,
    },
    /// Stream a shared Track into a private file (unauthenticated).
    Stream {
        #[arg(long)]
        token_file: PathBuf,
        #[arg(long)]
        track: String,
        #[arg(long)]
        out: PathBuf,
    },
}

pub fn run(command: &Command, client: &ApiClient, public: &ApiClient) -> Result<Outcome> {
    match command {
        Command::List { limit } => {
            let mut query = Vec::new();
            if let Some(limit) = limit {
                validate_limit(*limit)?;
                query.push(("limit".to_owned(), limit.to_string()));
            }
            Ok(Outcome::Report(command::call(
                client,
                "GET",
                "api/v1/shares",
                &query,
                None,
            )?))
        }
        Command::Create {
            target_kind,
            target_id,
            expires_in_days,
            max_uses,
            out,
            yes,
        } => {
            command::confirm("create public share", target_id, *yes)?;
            let mut body = json!({
                "targetKind": target_kind,
                "targetId": command::public_id(target_id)?
            });
            if let Some(days) = expires_in_days {
                if !(1..=365).contains(days) {
                    return Err(CliError::input("expires-in-days must be between 1 and 365"));
                }
                body["expiresInDays"] = json!(days);
            }
            if let Some(uses) = max_uses {
                if !(1..=100_000).contains(uses) {
                    return Err(CliError::input("max-uses must be between 1 and 100000"));
                }
                body["maxUses"] = json!(uses);
            }
            let value = command::call(client, "POST", "api/v1/shares", &[], Some(&body))?;
            command::write_value_file(out, &value, Output::Json)?;
            eprintln!(
                "share token written to the private output file; it is returned exactly once"
            );
            let mut report = value;
            if let Some(object) = report.as_object_mut() {
                object.remove("token");
                object.insert(
                    "sharePath".to_owned(),
                    json!("/api/v1/public/shares/<token>"),
                );
                object.insert(
                    "token_written_to".to_owned(),
                    json!(out.display().to_string()),
                );
            }
            Ok(Outcome::Report(report))
        }
        Command::Revoke { id, yes } => {
            command::confirm("revoke public share", id, *yes)?;
            let value = command::call(
                client,
                "DELETE",
                &format!("api/v1/shares/{}", command::public_id(id)?),
                &[],
                None,
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"revoked": true, "share_id": id})
            } else {
                value
            }))
        }
        Command::View {
            token_file,
            limit,
            cursor,
        } => {
            let token = read_token(token_file)?;
            let mut query = Vec::new();
            if let Some(limit) = limit {
                validate_limit(*limit)?;
                query.push(("limit".to_owned(), limit.to_string()));
            }
            if let Some(cursor) = cursor {
                if cursor.is_empty() || cursor.len() > 512 || cursor.chars().any(char::is_control) {
                    return Err(CliError::input(
                        "cursor must be 1–512 characters without control characters",
                    ));
                }
                query.push(("cursor".to_owned(), cursor.clone()));
            }
            Ok(Outcome::Report(command::call(
                public,
                "GET",
                &format!("api/v1/public/shares/{}", command::segment(&token)?),
                &query,
                None,
            )?))
        }
        Command::Stream {
            token_file,
            track,
            out,
        } => {
            let token = read_token(token_file)?;
            let response = public
                .public_stream(
                    &format!(
                        "api/v1/public/shares/{}/tracks/{}/stream",
                        command::segment(&token)?,
                        command::public_id(track)?
                    ),
                    &[],
                    "audio/*",
                )
                .map_err(command::forbidden_context)?;
            command::write_stream(response, Some(out))?;
            Ok(Outcome::Written)
        }
    }
}

fn read_token(path: &std::path::Path) -> Result<String> {
    let token = command::read_private_text(path, 4 * 1024)?;
    let token = token.trim().to_owned();
    if token.is_empty() || token.len() > 256 || !token.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err(CliError::input(
            "share token file must contain one nonempty printable token",
        ));
    }
    Ok(token)
}

fn validate_limit(limit: u32) -> Result<()> {
    if !(1..=100).contains(&limit) {
        return Err(CliError::input("limit must be between 1 and 100"));
    }
    Ok(())
}
