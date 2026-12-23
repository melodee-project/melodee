//! `MetaBrainz` full-export snapshot resolution, resumable download and SHA-256
//! verification (ADR-0104).

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt;
use sha2::{Digest, Sha256};

/// Core `MusicBrainz` dump filename.
pub const CORE_ARCHIVE: &str = "mbdump.tar.bz2";
/// Cover Art Archive metadata dump filename.
pub const CAA_ARCHIVE: &str = "mbdump-cover-art-archive.tar.bz2";

/// Verified downloaded snapshot files ready for streaming import.
#[derive(Debug, Clone)]
pub struct SnapshotFiles {
    /// Snapshot directory name (e.g. `20261216-002810`).
    pub snapshot: String,
    /// Snapshot cache directory containing the downloaded archives.
    pub snapshot_dir: PathBuf,
    /// Path to `mbdump.tar.bz2`.
    pub core_path: PathBuf,
    /// Path to `mbdump-cover-art-archive.tar.bz2`.
    pub caa_path: PathBuf,
    /// Verified SHA-256 hex digest of `mbdump.tar.bz2`.
    pub core_sha256: String,
    /// Verified SHA-256 hex digest of `mbdump-cover-art-archive.tar.bz2`.
    pub caa_sha256: String,
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(30))
        .user_agent(concat!(
            "Melodee/",
            env!("CARGO_PKG_VERSION"),
            " ( https://github.com/melodee-project/melodee )"
        ))
        .build()
        .map_err(|error| format!("building HTTP client: {error}"))
}

/// Validate a `MetaBrainz` snapshot identifier (digits and hyphens only).
pub fn validate_snapshot_id(snapshot: &str) -> Result<(), String> {
    if snapshot.is_empty()
        || snapshot.len() > 40
        || !snapshot.chars().all(|ch| ch.is_ascii_digit() || ch == '-')
    {
        return Err(format!("invalid MusicBrainz snapshot id {snapshot:?}"));
    }
    Ok(())
}

/// Parse a `SHA256SUMS` manifest into filename -> lowercase hex digest.
pub fn parse_sha256_manifest(text: &str) -> Result<HashMap<String, String>, String> {
    let mut manifest = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((hash, name)) = line.split_once(char::is_whitespace) else {
            return Err(format!("malformed SHA256SUMS line: {line:?}"));
        };
        let name = name.trim().trim_start_matches('*');
        if hash.len() == 64 && hash.chars().all(|ch| ch.is_ascii_hexdigit()) {
            manifest.insert(name.to_owned(), hash.to_ascii_lowercase());
        }
    }
    Ok(manifest)
}

async fn get_text(http: &reqwest::Client, url: &str) -> Result<String, String> {
    let response = http
        .get(url)
        .send()
        .await
        .map_err(|error| format!("requesting {url}: {error}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("requesting {url} returned HTTP {status}"));
    }
    response
        .text()
        .await
        .map_err(|error| format!("reading {url}: {error}"))
}

/// Resolve the target snapshot ID from `LATEST` unless an explicit snapshot was requested.
pub async fn resolve_snapshot(base_url: &str, requested: Option<&str>) -> Result<String, String> {
    let snapshot = if let Some(value) = requested.map(str::trim).filter(|value| !value.is_empty()) {
        value.to_owned()
    } else {
        let http = client()?;
        let url = format!("{}/LATEST", base_url.trim_end_matches('/'));
        get_text(&http, &url).await?.trim().to_owned()
    };
    validate_snapshot_id(&snapshot)?;
    Ok(snapshot)
}

/// Download (or reuse and verify) `mbdump.tar.bz2` and `mbdump-cover-art-archive.tar.bz2`.
pub async fn ensure_snapshot_archives<F>(
    base_url: &str,
    archive_root: &Path,
    snapshot: &str,
    is_cancelled: F,
) -> Result<SnapshotFiles, String>
where
    F: Fn() -> bool,
{
    validate_snapshot_id(snapshot)?;
    let http = client()?;
    let base = base_url.trim_end_matches('/');
    let manifest_url = format!("{base}/{snapshot}/SHA256SUMS");
    let manifest_text = get_text(&http, &manifest_url).await?;
    let manifest = parse_sha256_manifest(&manifest_text)?;
    let core_sha256 = manifest
        .get(CORE_ARCHIVE)
        .cloned()
        .ok_or_else(|| format!("SHA256SUMS missing {CORE_ARCHIVE}"))?;
    let caa_sha256 = manifest
        .get(CAA_ARCHIVE)
        .cloned()
        .ok_or_else(|| format!("SHA256SUMS missing {CAA_ARCHIVE}"))?;

    let snapshot_dir = archive_root.join(snapshot);
    fs::create_dir_all(&snapshot_dir)
        .map_err(|error| format!("creating {}: {error}", snapshot_dir.display()))?;

    let caa_path = snapshot_dir.join(CAA_ARCHIVE);
    let caa_url = format!("{base}/{snapshot}/{CAA_ARCHIVE}");
    download_verified(&http, &caa_url, &caa_path, &caa_sha256, &is_cancelled).await?;

    let core_path = snapshot_dir.join(CORE_ARCHIVE);
    let core_url = format!("{base}/{snapshot}/{CORE_ARCHIVE}");
    download_verified(&http, &core_url, &core_path, &core_sha256, &is_cancelled).await?;

    Ok(SnapshotFiles {
        snapshot: snapshot.to_owned(),
        snapshot_dir,
        core_path,
        caa_path,
        core_sha256,
        caa_sha256,
    })
}

async fn download_verified<F>(
    http: &reqwest::Client,
    url: &str,
    dest: &Path,
    expected_sha256: &str,
    is_cancelled: &F,
) -> Result<(), String>
where
    F: Fn() -> bool,
{
    if dest.exists() {
        let actual = sha256_file(dest)?;
        if actual == expected_sha256 {
            return Ok(());
        }
        let _ = fs::remove_file(dest);
    }
    let part = dest.with_extension("bz2.part");
    let existing_len = fs::metadata(&part).map_or(0, |meta| meta.len());
    let mut request = http.get(url);
    if existing_len > 0 {
        request = request.header(reqwest::header::RANGE, format!("bytes={existing_len}-"));
    }
    let response = request
        .send()
        .await
        .map_err(|error| format!("downloading {url}: {error}"))?;
    let status = response.status();
    let append = status == reqwest::StatusCode::PARTIAL_CONTENT && existing_len > 0;
    if !status.is_success() && !append {
        if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
            let _ = fs::remove_file(&part);
        }
        return Err(format!("downloading {url} returned HTTP {status}"));
    }
    let mut file = if append {
        OpenOptions::new()
            .append(true)
            .open(&part)
            .map_err(|error| format!("opening {}: {error}", part.display()))?
    } else {
        File::create(&part).map_err(|error| format!("creating {}: {error}", part.display()))?
    };
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        if is_cancelled() {
            return Err("cancelled".to_owned());
        }
        let bytes = chunk.map_err(|error| format!("reading stream {url}: {error}"))?;
        file.write_all(&bytes)
            .map_err(|error| format!("writing {}: {error}", part.display()))?;
    }
    file.flush()
        .map_err(|error| format!("flushing {}: {error}", part.display()))?;
    drop(file);

    let actual = sha256_file(&part)?;
    if actual != expected_sha256 {
        let _ = fs::remove_file(&part);
        return Err(format!(
            "checksum mismatch for {}: expected {expected_sha256}, got {actual}",
            dest.display()
        ));
    }
    fs::rename(&part, dest)
        .map_err(|error| format!("renaming {} -> {}: {error}", part.display(), dest.display()))?;
    Ok(())
}

/// Remove downloaded snapshot archives after a successful atomic schema swap
/// when `keep_archives` is false (ADR-0104-C03).
pub fn cleanup_snapshot_archives(files: &SnapshotFiles) {
    let _ = fs::remove_file(&files.core_path);
    let _ = fs::remove_file(&files.caa_path);
    let _ = fs::remove_dir(&files.snapshot_dir);
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file =
        File::open(path).map_err(|error| format!("opening {}: {error}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0_u8; 256 * 1024];
    loop {
        let read = file
            .read(&mut buf)
            .map_err(|error| format!("hashing {}: {error}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    let digest = hasher.finalize();
    Ok(hex_lower(&digest))
}

fn hex_lower(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(DIGITS[usize::from(byte >> 4)] as char);
        out.push(DIGITS[usize::from(byte & 0x0f)] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_snapshot_ids_strictly() {
        assert!(validate_snapshot_id("20261216-002810").is_ok());
        assert!(validate_snapshot_id("../etc/passwd").is_err());
        assert!(validate_snapshot_id("").is_err());
    }

    #[test]
    fn parses_sha256_manifest() {
        let hash = "a".repeat(64);
        let text = format!("{hash} *mbdump.tar.bz2\n{hash}  mbdump-cover-art-archive.tar.bz2\n");
        let parsed = parse_sha256_manifest(&text).expect("manifest");
        assert_eq!(
            parsed.get(CORE_ARCHIVE).map(String::as_str),
            Some(hash.as_str())
        );
        assert_eq!(
            parsed.get(CAA_ARCHIVE).map(String::as_str),
            Some(hash.as_str())
        );
    }
}
