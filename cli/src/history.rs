//! Personal listening history and statistics.
//!
//! The server derives the listener from the credential; there is no
//! cross-account parameter. Only qualified plays are reported. Ranges are epoch
//! milliseconds with an exclusive end and the server owns duration/range bounds.

use crate::{
    client::ApiClient,
    command::{self, Outcome},
    error::{CliError, Result},
    output::Output,
};
use clap::Subcommand;

#[derive(Subcommand, Debug)]
pub enum Command {
    /// List qualified personal plays, newest first.
    List {
        /// Inclusive epoch-millisecond start.
        #[arg(long)]
        from_millis: Option<i64>,
        /// Exclusive epoch-millisecond end.
        #[arg(long)]
        to_millis: Option<i64>,
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
    /// Distinct recently played Tracks with qualified play counts.
    Recent {
        #[arg(long)]
        limit: Option<u32>,
    },
    /// Totals, local-day buckets and Track/Artist/Release charts.
    Stats {
        #[arg(long)]
        from_millis: Option<i64>,
        #[arg(long)]
        to_millis: Option<i64>,
        /// IANA timezone affecting only local-day buckets.
        #[arg(long)]
        timezone: Option<String>,
        #[arg(long)]
        limit: Option<u32>,
    },
}

pub fn run(command: &Command, client: &ApiClient, _output: Output) -> Result<Outcome> {
    match command {
        Command::List {
            from_millis,
            to_millis,
            limit,
            cursor,
        } => {
            let query = range_query(*from_millis, *to_millis)?;
            let mut query = query;
            if let Some(limit) = limit {
                validate_limit(*limit)?;
                query.push(("limit".to_owned(), limit.to_string()));
            }
            if let Some(cursor) = cursor {
                validate_cursor(cursor)?;
                query.push(("cursor".to_owned(), cursor.clone()));
            }
            Ok(Outcome::Report(command::call(
                client,
                "GET",
                "api/v1/history",
                &query,
                None,
            )?))
        }
        Command::Recent { limit } => {
            let mut query = Vec::new();
            if let Some(limit) = limit {
                validate_limit(*limit)?;
                query.push(("limit".to_owned(), limit.to_string()));
            }
            Ok(Outcome::Report(command::call(
                client,
                "GET",
                "api/v1/history/recent",
                &query,
                None,
            )?))
        }
        Command::Stats {
            from_millis,
            to_millis,
            timezone,
            limit,
        } => {
            let mut query = range_query(*from_millis, *to_millis)?;
            if let Some(timezone) = timezone {
                if timezone.is_empty()
                    || timezone.len() > 64
                    || timezone.chars().any(char::is_control)
                {
                    return Err(CliError::input(
                        "timezone must be a nonempty IANA name of at most 64 characters",
                    ));
                }
                query.push(("timezone".to_owned(), timezone.clone()));
            }
            if let Some(limit) = limit {
                validate_limit(*limit)?;
                query.push(("limit".to_owned(), limit.to_string()));
            }
            Ok(Outcome::Report(command::call(
                client,
                "GET",
                "api/v1/stats/listening",
                &query,
                None,
            )?))
        }
    }
}

fn range_query(from: Option<i64>, to: Option<i64>) -> Result<Vec<(String, String)>> {
    if let Some(value) = from
        && value < 0
    {
        return Err(CliError::input("from-millis must be non-negative"));
    }
    if let Some(value) = to
        && value < 0
    {
        return Err(CliError::input("to-millis must be non-negative"));
    }
    if let (Some(from), Some(to)) = (from, to)
        && from >= to
    {
        return Err(CliError::input("from-millis must be before to-millis"));
    }
    let mut query = Vec::new();
    if let Some(from) = from {
        query.push(("fromMillis".to_owned(), from.to_string()));
    }
    if let Some(to) = to {
        query.push(("toMillis".to_owned(), to.to_string()));
    }
    Ok(query)
}

fn validate_limit(limit: u32) -> Result<()> {
    if !(1..=100).contains(&limit) {
        return Err(CliError::input("limit must be between 1 and 100"));
    }
    Ok(())
}

fn validate_cursor(cursor: &str) -> Result<()> {
    if cursor.is_empty() || cursor.len() > 512 || cursor.chars().any(char::is_control) {
        return Err(CliError::input(
            "cursor must be 1–512 characters without control characters",
        ));
    }
    Ok(())
}
