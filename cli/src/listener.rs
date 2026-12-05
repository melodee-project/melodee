//! Listener-state commands: independent favorite/rating/dislike facts,
//! preferences (including genre exclusions), the closed genre registry and
//! automatic-playback selection.
//!
//! These operations accept either a device credential carrying
//! `listener.read`/`listener.write` (the scopes are bound to the owning account)
//! or a native interactive session. Account-security and credential-management
//! routes remain interactive-session-only (`auth login --method magic-link`);
//! never synthesize one listener fact from another.

use crate::{
    client::ApiClient,
    command::{self, Outcome},
    error::{CliError, Result},
    output::Output,
};
use clap::Subcommand;
use serde_json::{Value, json};

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Show favorite, rating and dislike for one canonical Track.
    State { track_id: String },
    /// Manage the independent 1–5 rating fact.
    Rating {
        #[command(subcommand)]
        command: RatingCommand,
    },
    /// Manage the independent dislike fact.
    Dislike {
        #[command(subcommand)]
        command: DislikeCommand,
    },
    /// Inspect or replace playback preferences.
    Preferences {
        #[command(subcommand)]
        command: PreferencesCommand,
    },
    /// List the closed, versioned canonical genre registry.
    Genres,
    /// Inspect or change this account's community rating-sharing consent.
    CommunitySharing {
        #[command(subcommand)]
        command: CommunitySharingCommand,
    },
}

#[derive(Subcommand, Debug)]
pub enum CommunitySharingCommand {
    /// Show the current account's rating-sharing consent and revision.
    Show,
    /// Set the current account's consent with an expected revision guard.
    Set {
        /// Desired consent; the change affects only the current account.
        #[arg(action = clap::ArgAction::Set, value_parser = clap::value_parser!(bool))]
        value: bool,
        /// Expected current revision; use 0 before the first write.
        #[arg(long, allow_hyphen_values = true)]
        revision: i64,
    },
}

#[derive(Subcommand, Debug)]
pub enum RatingCommand {
    /// Set a rating (1–5). A rating does not imply a favorite.
    Set { track_id: String, rating: u8 },
    /// Clear only the rating; favorite and dislike are untouched.
    Clear { track_id: String },
}

#[derive(Subcommand, Debug)]
pub enum DislikeCommand {
    /// Mark a dislike; this excludes the Track from automatic playback only.
    Set { track_id: String },
    /// Clear only the dislike.
    Clear { track_id: String },
}

#[derive(Subcommand, Debug)]
pub enum PreferencesCommand {
    /// Show the complete preference document.
    Show,
    /// Replace the complete preference document.
    Set {
        /// Enable automatic playback.
        #[arg(long, value_parser = clap::value_parser!(bool))]
        autoplay_enabled: Option<bool>,
        /// Prefer lossless assets.
        #[arg(long, value_parser = clap::value_parser!(bool))]
        prefer_lossless: Option<bool>,
        /// Record scrobbles.
        #[arg(long, value_parser = clap::value_parser!(bool))]
        scrobble_enabled: Option<bool>,
        /// Canonical genre public id to exclude; repeat up to 200.
        #[arg(long = "exclude-genre")]
        excluded_genre_ids: Vec<String>,
    },
    /// Add canonical genres to the exclusion set, preserving other preferences.
    ExcludeGenre {
        /// One or more canonical genre public ids.
        #[arg(required = true)]
        genre_ids: Vec<String>,
    },
    /// Remove canonical genres from the exclusion set.
    IncludeGenre {
        #[arg(required = true)]
        genre_ids: Vec<String>,
    },
}

pub fn run(command: &Command, client: &ApiClient, _output: Output) -> Result<Outcome> {
    match command {
        Command::State { track_id } => Ok(Outcome::Report(command::call(
            client,
            "GET",
            &format!(
                "api/v1/tracks/{}/listener-state",
                command::public_id(track_id)?
            ),
            &[],
            None,
        )?)),
        Command::Rating { command } => match command {
            RatingCommand::Set { track_id, rating } => {
                if !(1..=5).contains(rating) {
                    return Err(CliError::input("rating must be between 1 and 5"));
                }
                let value = command::call(
                    client,
                    "PUT",
                    &format!("api/v1/tracks/{}/rating", command::public_id(track_id)?),
                    &[],
                    Some(&json!({"rating": rating})),
                )?;
                Ok(Outcome::Report(if value.is_null() {
                    json!({"track_id": track_id, "rating": rating})
                } else {
                    value
                }))
            }
            RatingCommand::Clear { track_id } => {
                let value = command::call(
                    client,
                    "DELETE",
                    &format!("api/v1/tracks/{}/rating", command::public_id(track_id)?),
                    &[],
                    None,
                )?;
                Ok(Outcome::Report(if value.is_null() {
                    json!({"track_id": track_id, "rating": null})
                } else {
                    value
                }))
            }
        },
        Command::Dislike { command } => match command {
            DislikeCommand::Set { track_id } => {
                let value = command::call(
                    client,
                    "PUT",
                    &format!("api/v1/tracks/{}/dislike", command::public_id(track_id)?),
                    &[],
                    None,
                )?;
                Ok(Outcome::Report(if value.is_null() {
                    json!({"track_id": track_id, "disliked": true})
                } else {
                    value
                }))
            }
            DislikeCommand::Clear { track_id } => {
                let value = command::call(
                    client,
                    "DELETE",
                    &format!("api/v1/tracks/{}/dislike", command::public_id(track_id)?),
                    &[],
                    None,
                )?;
                Ok(Outcome::Report(if value.is_null() {
                    json!({"track_id": track_id, "disliked": false})
                } else {
                    value
                }))
            }
        },
        Command::Preferences { command } => match command {
            PreferencesCommand::Show => Ok(Outcome::Report(preferences(client)?)),
            PreferencesCommand::Set {
                autoplay_enabled,
                prefer_lossless,
                scrobble_enabled,
                excluded_genre_ids,
            } => {
                let (Some(autoplay_enabled), Some(prefer_lossless), Some(scrobble_enabled)) =
                    (autoplay_enabled, prefer_lossless, scrobble_enabled)
                else {
                    return Err(CliError::input(
                        "preference set requires all of --autoplay-enabled, --prefer-lossless and --scrobble-enabled; use exclude-genre/include-genre for targeted changes",
                    ));
                };
                validate_genres(excluded_genre_ids)?;
                let body = json!({
                    "autoplayEnabled": autoplay_enabled,
                    "preferLossless": prefer_lossless,
                    "scrobbleEnabled": scrobble_enabled,
                    "excludedGenreIds": excluded_genre_ids
                });
                Ok(Outcome::Report(set_preferences(client, &body)?))
            }
            PreferencesCommand::ExcludeGenre { genre_ids } => {
                validate_genres(genre_ids)?;
                let mut preferences = preferences(client)?;
                let mut excluded: Vec<Value> = preferences["excludedGenreIds"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                for id in genre_ids {
                    if !excluded
                        .iter()
                        .any(|existing| existing.as_str() == Some(id))
                    {
                        excluded.push(json!(id));
                    }
                }
                if excluded.len() > 200 {
                    return Err(CliError::input("at most 200 genres may be excluded"));
                }
                preferences["excludedGenreIds"] = Value::Array(excluded);
                Ok(Outcome::Report(set_preferences(client, &preferences)?))
            }
            PreferencesCommand::IncludeGenre { genre_ids } => {
                validate_genres(genre_ids)?;
                let mut preferences = preferences(client)?;
                let excluded: Vec<Value> = preferences["excludedGenreIds"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|existing| {
                        !genre_ids
                            .iter()
                            .any(|id| existing.as_str() == Some(id.as_str()))
                    })
                    .collect();
                preferences["excludedGenreIds"] = Value::Array(excluded);
                Ok(Outcome::Report(set_preferences(client, &preferences)?))
            }
        },
        Command::Genres => Ok(Outcome::Report(command::call(
            client,
            "GET",
            "api/v1/genres",
            &[],
            None,
        )?)),
        Command::CommunitySharing { command } => match command {
            CommunitySharingCommand::Show => Ok(Outcome::Report(command::call(
                client,
                "GET",
                "api/v1/listener/community-sharing",
                &[],
                None,
            )?)),
            CommunitySharingCommand::Set { value, revision } => {
                if *revision < 0 {
                    return Err(CliError::input("revision must be non-negative"));
                }
                Ok(Outcome::Report(command::call(
                    client,
                    "PUT",
                    "api/v1/listener/community-sharing",
                    &[],
                    Some(&json!({
                        "shareRatingsWithCommunity": value,
                        "revision": revision
                    })),
                )?))
            }
        },
    }
}

fn preferences(client: &ApiClient) -> Result<Value> {
    command::call(client, "GET", "api/v1/auth/preferences", &[], None)
}

fn set_preferences(client: &ApiClient, body: &Value) -> Result<Value> {
    command::call(client, "PUT", "api/v1/auth/preferences", &[], Some(body))
}

fn validate_genres(ids: &[String]) -> Result<()> {
    if ids.len() > 200 {
        return Err(CliError::input("at most 200 genres may be excluded"));
    }
    for id in ids {
        command::public_id(id)?;
    }
    Ok(())
}

/// Automatic playback selection command (shared by the `playback` group).
pub fn autoplay(client: &ApiClient, limit: Option<u32>, seed: Option<&str>) -> Result<Outcome> {
    let mut query = Vec::new();
    if let Some(limit) = limit {
        if !(1..=100).contains(&limit) {
            return Err(CliError::input("limit must be between 1 and 100"));
        }
        query.push(("limit".to_owned(), limit.to_string()));
    }
    if let Some(seed) = seed {
        if seed.is_empty() || seed.len() > 128 || seed.chars().any(char::is_control) {
            return Err(CliError::input(
                "seed must be 1–128 characters without control characters",
            ));
        }
        query.push(("seed".to_owned(), seed.to_owned()));
    }
    Ok(Outcome::Report(command::call(
        client,
        "GET",
        "api/v1/playback/autoplay",
        &query,
        None,
    )?))
}

/// Report one explicit play fact. Qualification is server-owned.
pub fn report_play(
    client: &ApiClient,
    track: &str,
    event_id: &str,
    played_ms: u64,
    completion: &str,
    occurred_at_millis: Option<u64>,
) -> Result<Outcome> {
    if event_id.trim().is_empty() || event_id.len() > 200 || event_id.chars().any(char::is_control)
    {
        return Err(CliError::input("event id must be 1–200 characters"));
    }
    if played_ms > 24 * 60 * 60 * 1_000 {
        return Err(CliError::input("played-ms must be at most 24 hours"));
    }
    let mut body = json!({
        "eventId": event_id,
        "trackId": command::public_id(track)?,
        "playedMs": played_ms,
        "completion": completion
    });
    if let Some(value) = occurred_at_millis {
        body["occurredAtMillis"] = json!(value);
    }
    Ok(Outcome::Report(command::call(
        client,
        "POST",
        "api/v1/plays",
        &[],
        Some(&body),
    )?))
}
