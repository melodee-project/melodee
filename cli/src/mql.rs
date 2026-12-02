//! MQL commands over the server-owned MQL implementation.
//!
//! The CLI never parses or evaluates MQL semantics. It forwards query text to
//! `POST /api/v1/mql/validate` or `POST /api/v1/mql/execute` and renders the
//! server's authoritative validation diagnostics / result page. Local checks are
//! limited to transport bounds (size and emptiness) and are not presented as
//! validation.

use crate::{
    client::ApiClient,
    command::{self, Outcome},
    error::{CliError, Result},
    output::Output,
};
use clap::Subcommand;
use serde_json::{Value, json};
use std::path::PathBuf;

const MAX_QUERY_BYTES: usize = 2_000;

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Inspect a historical MQL wrapper or raw text locally; not a validator.
    Inspect { file: PathBuf },
    /// Show the versioned server field registry (`mql/1`).
    Fields,
    /// Validate a query with the server and print structured diagnostics.
    Validate {
        /// MQL query text (quote it in the shell).
        #[arg(value_name = "QUERY", conflicts_with = "file")]
        query: Option<String>,
        /// Read the query from a UTF-8 file instead of an argument.
        #[arg(long, conflicts_with = "query")]
        file: Option<PathBuf>,
        /// Exit 4 when the server reports the query invalid.
        #[arg(long)]
        fail_on_invalid: bool,
    },
    /// Execute a query and print the server-owned result page.
    Execute {
        #[arg(value_name = "QUERY", conflicts_with = "file")]
        query: Option<String>,
        #[arg(long, conflicts_with = "query")]
        file: Option<PathBuf>,
        /// Page size, 1–100 (server default 25).
        #[arg(long)]
        limit: Option<u32>,
        /// Opaque cursor returned by a previous execution.
        #[arg(long)]
        cursor: Option<String>,
    },
    /// Execute with a small default page for a human preview.
    ///
    /// This executes the read-only server query; it never stores anything.
    Preview {
        #[arg(value_name = "QUERY", conflicts_with = "file")]
        query: Option<String>,
        #[arg(long, conflicts_with = "query")]
        file: Option<PathBuf>,
        /// Page size, 1–100 (default 10).
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
}

pub fn run(command: &Command, client: &ApiClient, _output: Output) -> Result<Outcome> {
    match command {
        Command::Inspect { file } => Ok(Outcome::Report(crate::formats::mql(file)?)),
        Command::Fields => Ok(Outcome::Report(command::call(
            client,
            "GET",
            "api/v1/mql/fields",
            &[],
            None,
        )?)),
        Command::Validate {
            query,
            file,
            fail_on_invalid,
        } => {
            let query = read_query(query.as_deref(), file.as_deref())?;
            let value = command::call(
                client,
                "POST",
                "api/v1/mql/validate",
                &[],
                Some(&json!({"query": query})),
            )?;
            let valid = value["valid"].as_bool().ok_or_else(|| {
                CliError::contract("MQL validation response omitted the valid flag")
            })?;
            if !valid && *fail_on_invalid {
                Ok(Outcome::ReportExit(value, 4))
            } else {
                Ok(Outcome::Report(value))
            }
        }
        Command::Execute {
            query,
            file,
            limit,
            cursor,
        } => {
            let query = read_query(query.as_deref(), file.as_deref())?;
            let value = execute(client, &query, *limit, cursor.as_deref())?;
            Ok(Outcome::Report(value))
        }
        Command::Preview {
            query,
            file,
            limit,
            cursor,
        } => {
            let query = read_query(query.as_deref(), file.as_deref())?;
            let value = execute(client, &query, Some(limit.unwrap_or(10)), cursor.as_deref())?;
            let mut preview = value;
            preview["preview"] = json!(true);
            preview["note"] = json!(
                "read-only preview; the query was executed by the server and nothing was stored"
            );
            Ok(Outcome::Report(preview))
        }
    }
}

fn read_query(query: Option<&str>, file: Option<&std::path::Path>) -> Result<String> {
    let text = match (query, file) {
        (Some(text), None) => text.to_owned(),
        (None, Some(path)) => command::read_private_text(path, 64 * 1024).map_err(|_| {
            CliError::input("cannot read the MQL query file within its 64 KiB bound")
        })?,
        _ => return Err(CliError::input("pass exactly one of QUERY or --file")),
    };
    let text = text.trim_end_matches(['\r', '\n']).to_owned();
    if text.trim().is_empty() {
        return Err(CliError::input("MQL query must not be empty"));
    }
    if text.len() > MAX_QUERY_BYTES {
        return Err(CliError::input(format!(
            "MQL query must be at most {MAX_QUERY_BYTES} UTF-8 bytes"
        )));
    }
    if text.contains('\0') {
        return Err(CliError::input("MQL query must not contain NUL"));
    }
    Ok(text)
}

fn execute(
    client: &ApiClient,
    query: &str,
    limit: Option<u32>,
    cursor: Option<&str>,
) -> Result<Value> {
    if let Some(limit) = limit
        && !(1..=100).contains(&limit)
    {
        return Err(CliError::input("limit must be between 1 and 100"));
    }
    if let Some(cursor) = cursor
        && (cursor.is_empty() || cursor.len() > 512 || cursor.chars().any(char::is_control))
    {
        return Err(CliError::input(
            "cursor must be 1–512 characters without control characters",
        ));
    }
    let mut body = json!({"query": query});
    if let Some(limit) = limit {
        body["limit"] = json!(limit);
    }
    if let Some(cursor) = cursor {
        body["cursor"] = json!(cursor);
    }
    command::call(client, "POST", "api/v1/mql/execute", &[], Some(&body))
}
