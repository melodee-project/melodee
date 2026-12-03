//! Personal inbox and notification subscriptions.
//!
//! A device credential carrying `listener.read`/`listener.write` reaches only
//! the owning account's inbox; an interactive session also works. Subscriptions
//! replace the caller's complete set, so targeted changes read the current set
//! first.

use crate::{
    client::ApiClient,
    command::{self, Outcome},
    error::{CliError, Result},
    output::Output,
};
use clap::Subcommand;
use serde_json::{Value, json};
use std::path::PathBuf;

const CHANNELS: &[&str] = &["in_app", "email", "telegram"];
const SEVERITIES: &[&str] = &["info", "warning", "critical"];

#[derive(Subcommand, Debug)]
pub enum Command {
    /// List the sanitized in-app inbox, newest first.
    List {
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        unread_only: bool,
    },
    /// Mark one notification read.
    Read { id: String },
    /// Mark every notification read.
    ReadAll,
    /// Show the complete subscription set.
    Subscriptions,
    /// Replace the complete subscription set from a JSON file.
    SetSubscriptions { file: PathBuf },
    /// Add or replace one channel subscription.
    Subscribe {
        #[arg(long, value_parser = ["in_app", "email", "telegram"])]
        channel: String,
        #[arg(long, value_parser = ["info", "warning", "critical"], default_value = "warning")]
        minimum_severity: String,
        /// Event kind allow-list; omit to receive every event kind.
        #[arg(long = "event-kind")]
        event_kinds: Vec<String>,
        /// Store the subscription disabled instead of removing it.
        #[arg(long)]
        disabled: bool,
    },
    /// Remove one channel subscription.
    Unsubscribe {
        #[arg(long, value_parser = ["in_app", "email", "telegram"])]
        channel: String,
    },
}

pub fn run(command: &Command, client: &ApiClient, _output: Output) -> Result<Outcome> {
    match command {
        Command::List { limit, unread_only } => {
            let mut query = Vec::new();
            if let Some(limit) = limit {
                if !(1..=100).contains(limit) {
                    return Err(CliError::input("limit must be between 1 and 100"));
                }
                query.push(("limit".to_owned(), limit.to_string()));
            }
            if *unread_only {
                query.push(("unreadOnly".to_owned(), "true".to_owned()));
            }
            Ok(Outcome::Report(command::call(
                client,
                "GET",
                "api/v1/notifications",
                &query,
                None,
            )?))
        }
        Command::Read { id } => {
            let value = command::call(
                client,
                "PUT",
                &format!("api/v1/notifications/{}/read", command::public_id(id)?),
                &[],
                None,
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"read": true, "notification_id": id})
            } else {
                value
            }))
        }
        Command::ReadAll => {
            let value = command::call(client, "PUT", "api/v1/notifications/read-all", &[], None)?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"read": true, "all": true})
            } else {
                value
            }))
        }
        Command::Subscriptions => Ok(Outcome::Report(subscriptions(client)?)),
        Command::SetSubscriptions { file } => {
            let body = command::read_json_file(file, 1024 * 1024)?;
            validate_subscriptions(&body)?;
            Ok(Outcome::Report(set_subscriptions(client, &body)?))
        }
        Command::Subscribe {
            channel,
            minimum_severity,
            event_kinds,
            disabled,
        } => {
            if event_kinds.len() > 50 {
                return Err(CliError::input("at most 50 event kinds are allowed"));
            }
            for kind in event_kinds {
                if kind.trim().is_empty() || kind.len() > 128 || kind.chars().any(char::is_control)
                {
                    return Err(CliError::input("event kinds must be 1–128 characters"));
                }
            }
            let current = subscriptions(client)?;
            let mut items: Vec<Value> = current["items"].as_array().cloned().unwrap_or_default();
            items.retain(|item| item["channel"].as_str() != Some(channel.as_str()));
            items.push(json!({
                "channel": channel,
                "minimumSeverity": minimum_severity,
                "enabled": !disabled,
                "eventKinds": event_kinds
            }));
            if items.len() > 3 {
                return Err(CliError::input(
                    "at most three channel subscriptions are allowed",
                ));
            }
            Ok(Outcome::Report(set_subscriptions(
                client,
                &json!({"items": items}),
            )?))
        }
        Command::Unsubscribe { channel } => {
            let current = subscriptions(client)?;
            let mut items: Vec<Value> = current["items"].as_array().cloned().unwrap_or_default();
            let before = items.len();
            items.retain(|item| item["channel"].as_str() != Some(channel.as_str()));
            if items.len() == before {
                return Err(CliError::input(format!("no {channel} subscription exists")));
            }
            Ok(Outcome::Report(set_subscriptions(
                client,
                &json!({"items": items}),
            )?))
        }
    }
}

fn subscriptions(client: &ApiClient) -> Result<Value> {
    command::call(
        client,
        "GET",
        "api/v1/auth/notification-subscriptions",
        &[],
        None,
    )
}

fn set_subscriptions(client: &ApiClient, body: &Value) -> Result<Value> {
    command::call(
        client,
        "PUT",
        "api/v1/auth/notification-subscriptions",
        &[],
        Some(body),
    )
}

fn validate_subscriptions(body: &Value) -> Result<()> {
    let items = body["items"]
        .as_array()
        .ok_or_else(|| CliError::input("subscription body must contain an items array"))?;
    if items.len() > 3 {
        return Err(CliError::input(
            "at most three channel subscriptions are allowed",
        ));
    }
    let mut seen = std::collections::HashSet::new();
    for item in items {
        let channel = item["channel"]
            .as_str()
            .ok_or_else(|| CliError::input("subscription is missing channel"))?;
        if !CHANNELS.contains(&channel) {
            return Err(CliError::input(format!("unknown channel {channel:?}")));
        }
        if !seen.insert(channel) {
            return Err(CliError::input(format!(
                "channel {channel} is subscribed more than once"
            )));
        }
        let severity = item["minimumSeverity"]
            .as_str()
            .ok_or_else(|| CliError::input("subscription is missing minimumSeverity"))?;
        if !SEVERITIES.contains(&severity) {
            return Err(CliError::input(format!(
                "unknown minimum severity {severity:?}"
            )));
        }
        if !item["enabled"].is_boolean() {
            return Err(CliError::input("subscription is missing enabled"));
        }
        if let Some(kinds) = item.get("eventKinds") {
            let kinds = kinds
                .as_array()
                .ok_or_else(|| CliError::input("eventKinds must be an array"))?;
            if kinds.len() > 50 {
                return Err(CliError::input("at most 50 event kinds are allowed"));
            }
        }
    }
    Ok(())
}
