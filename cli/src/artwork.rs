//! Immutable public artwork-variant retrieval.
//!
//! The operation is unauthenticated and returns `image/jpeg`; bytes are streamed
//! to a private file rather than buffered in memory or printed to stdout.

use crate::{
    admin::create_output,
    client::{self, ApiClient},
    error::{CliError, Result},
};
use reqwest::{StatusCode, header};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

/// Client-side ceiling for one immutable variant (the server publishes 500 px
/// JPEG derivatives; this is a defensive bound, not a protocol size claim).
const MAX_VARIANT_BYTES: u64 = 16 * 1024 * 1024;

fn part_path(destination: &Path) -> PathBuf {
    PathBuf::from(format!("{}.part", destination.display()))
}

/// Retrieve one published artwork variant to `destination`.
///
/// A conditional request with a matching validator returns `304` and does not
/// touch an existing destination file.
///
/// # Errors
/// Returns input, transport, contract or I/O errors; a failed transfer removes
/// the partial file.
pub fn show(
    client: &ApiClient,
    artwork_id: &str,
    revision: u32,
    size: u32,
    destination: &Path,
    if_none_match: Option<&str>,
) -> Result<Value> {
    client::validate_id(artwork_id)?;
    if revision == 0 || revision > i32::MAX as u32 {
        return Err(CliError::input("artwork revision must be at least 1"));
    }
    if !matches!(size, 100 | 250 | 500) {
        return Err(CliError::input(
            "artwork size must be one of the published 100, 250 or 500 variants",
        ));
    }
    if let Some(value) = if_none_match
        && (value.is_empty() || value.chars().any(char::is_control))
    {
        return Err(CliError::input("If-None-Match validator is invalid"));
    }
    let path = format!("api/v1/artworks/{artwork_id}/{revision}/{size}");
    let response = client.artwork_variant(&path, if_none_match)?;
    let etag = response
        .headers()
        .get(header::ETAG)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    if response.status() == StatusCode::NOT_MODIFIED {
        return Ok(json!({
            "id": artwork_id,
            "revision": revision,
            "size": size,
            "not_modified": true,
            "etag": etag,
            "path": Value::Null,
        }));
    }
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_owned();
    if !content_type.starts_with("image/jpeg") {
        return Err(CliError::contract(
            "artwork variant response is not image/jpeg",
        ));
    }
    let cache_control = response
        .headers()
        .get(header::CACHE_CONTROL)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let part = part_path(destination);
    let mut writer = io::BufWriter::new(create_output(&part)?);
    let mut body = io::Read::take(response, MAX_VARIANT_BYTES + 1);
    let written = match io::copy(&mut body, &mut writer) {
        Ok(value) => value,
        Err(_) => {
            let _ = fs::remove_file(&part);
            return Err(CliError::io("cannot write artwork variant"));
        }
    };
    if writer.flush().is_err() {
        let _ = fs::remove_file(&part);
        return Err(CliError::io("cannot flush artwork variant"));
    }
    drop(writer);
    if written > MAX_VARIANT_BYTES {
        let _ = fs::remove_file(&part);
        return Err(CliError::contract(
            "artwork variant exceeds the client transfer bound",
        ));
    }
    if fs::rename(&part, destination).is_err() {
        let _ = fs::remove_file(&part);
        return Err(CliError::io("cannot publish artwork variant file"));
    }
    Ok(json!({
        "id": artwork_id,
        "revision": revision,
        "size": size,
        "bytes": written,
        "content_type": content_type,
        "cache_control": cache_control,
        "etag": etag,
        "not_modified": false,
        "path": crate::output::safe_text(&destination.display().to_string()),
    }))
}
