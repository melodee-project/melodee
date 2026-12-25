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

/// Client-side ceiling for one immutable variant or owner cover (defensive
/// bound, not a protocol size claim).
const MAX_VARIANT_BYTES: u64 = 16 * 1024 * 1024;
const OWNER_ARTWORK_KINDS: &[&str] = &["artist", "release", "track", "playlist", "curation"];

fn part_path(destination: &Path) -> PathBuf {
    PathBuf::from(format!("{}.part", destination.display()))
}

fn validate_if_none_match(value: Option<&str>) -> Result<()> {
    if let Some(value) = value
        && (value.is_empty() || value.chars().any(char::is_control))
    {
        return Err(CliError::input("If-None-Match validator is invalid"));
    }
    Ok(())
}

fn stream_image_to_file(
    response: reqwest::blocking::Response,
    destination: &Path,
    allowed_types: &[&str],
    label: &str,
) -> Result<Value> {
    let etag = response
        .headers()
        .get(header::ETAG)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    if response.status() == StatusCode::NOT_MODIFIED {
        return Ok(json!({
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
    if !allowed_types
        .iter()
        .any(|prefix| content_type.starts_with(prefix))
    {
        return Err(CliError::contract(format!(
            "{label} response has unexpected content type"
        )));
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
            return Err(CliError::io(format!("cannot write {label}")));
        }
    };
    if writer.flush().is_err() {
        let _ = fs::remove_file(&part);
        return Err(CliError::io(format!("cannot flush {label}")));
    }
    drop(writer);
    if written > MAX_VARIANT_BYTES {
        let _ = fs::remove_file(&part);
        return Err(CliError::contract(format!(
            "{label} exceeds the client transfer bound"
        )));
    }
    if fs::rename(&part, destination).is_err() {
        let _ = fs::remove_file(&part);
        return Err(CliError::io(format!("cannot publish {label} file")));
    }
    Ok(json!({
        "bytes": written,
        "content_type": content_type,
        "cache_control": cache_control,
        "etag": etag,
        "not_modified": false,
        "path": crate::output::safe_text(&destination.display().to_string()),
    }))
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
    validate_if_none_match(if_none_match)?;
    let path = format!("api/v1/artworks/{artwork_id}/{revision}/{size}");
    let response = client.artwork_variant(&path, if_none_match)?;
    let mut report =
        stream_image_to_file(response, destination, &["image/jpeg"], "artwork variant")?;
    if let Some(object) = report.as_object_mut() {
        object.insert("id".to_owned(), json!(artwork_id));
        object.insert("revision".to_owned(), json!(revision));
        object.insert("size".to_owned(), json!(size));
    }
    Ok(report)
}

/// Retrieve the current primary cover (or built-in placeholder) for an owner.
///
/// # Errors
/// Returns input, transport, contract or I/O errors; a failed transfer removes
/// the partial file.
pub fn owner(
    client: &ApiClient,
    owner_kind: &str,
    owner_id: &str,
    destination: &Path,
    if_none_match: Option<&str>,
) -> Result<Value> {
    if !OWNER_ARTWORK_KINDS.contains(&owner_kind) {
        return Err(CliError::input(
            "owner kind must be artist, release, track, playlist or curation",
        ));
    }
    client::validate_id(owner_id)?;
    validate_if_none_match(if_none_match)?;
    let path = format!("api/v1/artworks/{owner_kind}/{owner_id}");
    let response = client.artwork_request(
        &path,
        "image/jpeg, image/png, image/webp, image/svg+xml",
        if_none_match,
    )?;
    let mut report = stream_image_to_file(
        response,
        destination,
        &["image/jpeg", "image/png", "image/webp", "image/svg+xml"],
        "owner artwork",
    )?;
    if let Some(object) = report.as_object_mut() {
        object.insert("owner_kind".to_owned(), json!(owner_kind));
        object.insert("owner_id".to_owned(), json!(owner_id));
    }
    Ok(report)
}
