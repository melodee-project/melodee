//! Shared test infrastructure. Every fixture is synthetic and generated in a
//! temporary directory; no real export or credential material is stored here.
#![allow(dead_code)]

use serde_json::Value;
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub fn run(args: &[&str]) -> Output {
    run_with_env(args, &[], &[])
}

pub fn run_with_env(args: &[&str], envs: &[(&str, &str)], remove: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_melodee"));
    command.args(args).stdin(Stdio::null());
    for name in remove {
        command.env_remove(name);
    }
    for (name, value) in envs {
        command.env(name, value);
    }
    command.output().expect("run melodee")
}

pub fn json_stdout(output: &Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("stdout must be JSON")
}

pub fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

pub fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// One synthetic HTTP response served once.
pub struct Response {
    pub status: &'static str,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
    pub delay: Option<Duration>,
}

impl Response {
    pub fn json(body: &str) -> Self {
        Self {
            status: "200 OK",
            headers: vec![("Content-Type", "application/json".to_owned())],
            body: body.as_bytes().to_vec(),
            delay: None,
        }
    }

    pub fn status(mut self, status: &'static str) -> Self {
        self.status = status;
        self
    }

    pub fn header(mut self, name: &'static str, value: &str) -> Self {
        self.headers.push((name, value.to_owned()));
        self
    }

    pub fn body(mut self, body: &[u8]) -> Self {
        self.body = body.to_vec();
        self
    }

    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = Some(delay);
        self
    }

    pub fn without_content_type(mut self) -> Self {
        self.headers
            .retain(|(name, _)| !name.eq_ignore_ascii_case("content-type"));
        self
    }
}

pub struct Mock {
    pub url: String,
    pub handle: JoinHandle<Vec<Vec<u8>>>,
}

impl Mock {
    pub fn requests(self) -> Vec<Vec<u8>> {
        self.handle.join().expect("mock server thread")
    }
}

fn accept(listener: &TcpListener, deadline: Instant) -> Option<std::net::TcpStream> {
    loop {
        match listener.accept() {
            Ok((stream, _)) => return Some(stream),
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline =>
            {
                thread::sleep(Duration::from_millis(5));
            }
            Err(_) => return None,
        }
    }
}

fn read_request(stream: &mut std::net::TcpStream) -> Vec<u8> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let mut request = Vec::new();
    let mut buffer = [0u8; 1024];
    while !request.windows(4).any(|window| window == b"\r\n\r\n") && request.len() < 16 * 1024 {
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => request.extend_from_slice(&buffer[..read]),
        }
    }
    let Some(headers_end) = request
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|index| index + 4)
    else {
        return request;
    };
    let headers = String::from_utf8_lossy(&request[..headers_end]);
    let content_length = headers.lines().find_map(|line| {
        line.split_once(':').and_then(|(name, value)| {
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())
                .flatten()
        })
    });
    if let Some(length) = content_length {
        while request.len() < headers_end + length {
            match stream.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(read) => request.extend_from_slice(&buffer[..read]),
            }
        }
    }
    request
}

/// Serve the responses in order on a loopback listener. A later accept attempt is
/// made only when more than one response is supplied, which lets a redirect test
/// prove that no second request was made.
pub fn serve(responses: Vec<Response>) -> Mock {
    assert!(!responses.is_empty());
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock listener");
    let address = listener.local_addr().expect("mock address");
    listener
        .set_nonblocking(true)
        .expect("nonblocking listener");
    let total = responses.len();
    let handle = thread::spawn(move || {
        let mut requests = Vec::new();
        for (index, response) in responses.into_iter().enumerate() {
            let deadline = Instant::now()
                + if index == 0 {
                    Duration::from_secs(8)
                } else {
                    // A later response exists only to detect an unwanted follow.
                    Duration::from_millis(500)
                };
            let Some(mut stream) = accept(&listener, deadline) else {
                break;
            };
            requests.push(read_request(&mut stream));
            if let Some(delay) = response.delay {
                thread::sleep(delay);
            }
            let mut head = format!("HTTP/1.1 {}\r\n", response.status);
            for (name, value) in &response.headers {
                head.push_str(&format!("{name}: {value}\r\n"));
            }
            head.push_str(&format!(
                "Content-Length: {}\r\nConnection: close\r\n\r\n",
                response.body.len()
            ));
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&response.body);
            let _ = stream.flush();
            if index + 1 < total {
                // Allow a client that wrongly follows a redirect to arrive.
                thread::sleep(Duration::from_millis(50));
            }
        }
        requests
    });
    Mock {
        url: format!("http://{address}"),
        handle,
    }
}

pub fn serve_one(response: Response) -> Mock {
    serve(vec![response])
}

pub fn write_zip(path: &Path, root: Option<&str>, files: &[(&str, &[u8])]) {
    write_zip_with_modes(
        path,
        root,
        &files
            .iter()
            .map(|(name, body)| (*name, *body, None))
            .collect::<Vec<_>>(),
    );
}

pub fn write_zip_with_modes(path: &Path, root: Option<&str>, files: &[(&str, &[u8], Option<u32>)]) {
    let file = std::fs::File::create(path).expect("create zip");
    let mut writer = zip::ZipWriter::new(file);
    if let Some(root) = root {
        writer
            .add_directory(
                format!("{root}/"),
                zip::write::SimpleFileOptions::default().unix_permissions(0o40700),
            )
            .expect("root directory");
    }
    for (name, body, mode) in files {
        let full = root.map_or_else(|| (*name).to_owned(), |root| format!("{root}/{name}"));
        let mut options = zip::write::SimpleFileOptions::default();
        if let Some(mode) = mode {
            options = options.unix_permissions(*mode);
        }
        writer.start_file(full, options).expect("zip member");
        writer.write_all(body).expect("write member");
    }
    writer.finish().expect("finish zip");
}

pub fn write_zip_with_symlink(
    path: &Path,
    root: Option<&str>,
    files: &[(&str, &[u8])],
    link: &str,
) {
    let file = std::fs::File::create(path).expect("create zip");
    let mut writer = zip::ZipWriter::new(file);
    if let Some(root) = root {
        writer
            .add_directory(
                format!("{root}/"),
                zip::write::SimpleFileOptions::default().unix_permissions(0o40700),
            )
            .expect("root directory");
    }
    for (name, body) in files {
        let full = root.map_or_else(|| (*name).to_owned(), |root| format!("{root}/{name}"));
        writer
            .start_file(full, zip::write::SimpleFileOptions::default())
            .expect("zip member");
        writer.write_all(body).expect("write member");
    }
    let name = root.map_or_else(|| link.to_owned(), |root| format!("{root}/{link}"));
    writer
        .add_symlink(name, "target", zip::write::SimpleFileOptions::default())
        .expect("symlink member");
    writer.finish().expect("finish zip");
}

pub fn write_zip_with_directory(
    path: &Path,
    root: Option<&str>,
    files: &[(&str, &[u8])],
    directory: &str,
) {
    let file = std::fs::File::create(path).expect("create zip");
    let mut writer = zip::ZipWriter::new(file);
    if let Some(root) = root {
        writer
            .add_directory(
                format!("{root}/"),
                zip::write::SimpleFileOptions::default().unix_permissions(0o40700),
            )
            .expect("root directory");
    }
    for (name, body) in files {
        let full = root.map_or_else(|| (*name).to_owned(), |root| format!("{root}/{name}"));
        writer
            .start_file(full, zip::write::SimpleFileOptions::default())
            .expect("zip member");
        writer.write_all(body).expect("write member");
    }
    writer
        .add_directory(
            directory,
            zip::write::SimpleFileOptions::default().unix_permissions(0o40700),
        )
        .expect("extra directory");
    writer.finish().expect("finish zip");
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

/// Minimal stored (uncompressed) ZIP writer that permits duplicate names, which
/// the normal `zip` writer rejects. Used only to prove the reader rejects them.
pub fn write_raw_zip(path: &Path, entries: &[(&str, &[u8])]) {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, body) in entries {
        let offset = out.len() as u32;
        let crc = crc32(body);
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(body);

        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&(body.len() as u32).to_le_bytes());
        central.extend_from_slice(&(body.len() as u32).to_le_bytes());
        central.extend_from_slice(&(name.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let central_offset = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&central_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    std::fs::write(path, out).expect("raw zip");
}

/// Deterministic schema-1 package builder used by the C2B tests.
pub struct ExportBuilder {
    pub root: Option<String>,
    pub members: BTreeMap<&'static str, Vec<u8>>,
}

pub const LEGACY_MEMBERS: [&str; 12] = [
    "users.ndjson",
    "groups.ndjson",
    "group-members.ndjson",
    "catalog-evidence.ndjson",
    "entity-states.ndjson",
    "track-plays.ndjson",
    "playlists.ndjson",
    "playlist-items.ndjson",
    "smart-playlists.ndjson",
    "bookmarks.ndjson",
    "playback-settings.ndjson",
    "equalizer-presets.ndjson",
];

impl ExportBuilder {
    pub fn new() -> Self {
        let mut members = BTreeMap::new();
        for name in LEGACY_MEMBERS {
            members.insert(name, Vec::new());
        }
        members.insert(
            "users.ndjson",
            ndjson(&[
                serde_json::json!({
                    "publicId": "00000000-0000-4000-8000-000000000001",
                    "username": "listener-one",
                    "email": "one@example.test",
                    "credential": {"algorithm": "synthetic", "hash": "SECRET-CREDENTIAL-SENTINEL"},
                    "isAdmin": false,
                    "isEditor": false,
                    "enabled": true,
                    "locked": false,
                    "blacklisted": false,
                    "createdAt": "2026-01-01T00:00:00.000000Z",
                    "updatedAt": "2026-01-01T00:00:00.000000Z",
                    "description": null,
                    "preferredLanguage": null,
                    "preferredTheme": null,
                    "timeZoneId": "UTC"
                }),
                serde_json::json!({
                    "publicId": "00000000-0000-4000-8000-000000000002",
                    "username": "listener-two",
                    "email": "two@example.test",
                    "credential": {"algorithm": "synthetic", "hash": "SECRET-CREDENTIAL-SENTINEL"},
                    "isAdmin": true,
                    "isEditor": false,
                    "enabled": true,
                    "locked": false,
                    "blacklisted": false,
                    "createdAt": "2026-01-01T00:00:00.000000Z",
                    "updatedAt": "2026-01-01T00:00:00.000000Z",
                    "description": null,
                    "preferredLanguage": null,
                    "preferredTheme": null,
                    "timeZoneId": "UTC"
                }),
            ]),
        );
        members.insert(
            "groups.ndjson",
            ndjson(&[serde_json::json!({
                "publicId": "00000000-0000-4000-8000-000000000010",
                "name": "Synthetic group",
                "createdAt": "2026-01-01T00:00:00Z",
                "updatedAt": "2026-01-01T00:00:00Z"
            })]),
        );
        members.insert(
            "catalog-evidence.ndjson",
            ndjson(&[
                serde_json::json!({
                    "kind": "artist",
                    "publicId": "00000000-0000-4000-8000-000000000101",
                    "artist": "Example Ensemble",
                    "artistMbid": null
                }),
                serde_json::json!({
                    "kind": "release",
                    "publicId": "00000000-0000-4000-8000-000000000102",
                    "artist": "Example Ensemble",
                    "artistMbid": null,
                    "release": "Example release",
                    "releaseDate": "2026-10-01",
                    "releaseMbid": null
                }),
                serde_json::json!({
                    "kind": "track",
                    "publicId": "00000000-0000-4000-8000-000000000103",
                    "artist": "Example Ensemble",
                    "artistMbid": null,
                    "title": "This is \"SPECIAL\"",
                    "release": "Example release",
                    "releaseDate": "2026-10-01",
                    "releaseMbid": null,
                    "trackMbid": null,
                    "trackNumber": 1,
                    "durationMs": 180000,
                    "fileSize": 100000,
                    "legacyFileHash": "synthetic-hash"
                }),
                serde_json::json!({
                    "kind": "track",
                    "publicId": "00000000-0000-4000-8000-000000000104",
                    "artist": "Étoile & Friends",
                    "artistMbid": null,
                    "title": "夜の道 — Déjà vu",
                    "release": "Example release",
                    "releaseDate": "2026-10-01",
                    "releaseMbid": null,
                    "trackMbid": null,
                    "trackNumber": 2,
                    "durationMs": 200000,
                    "fileSize": 120000,
                    "legacyFileHash": "synthetic-hash-2"
                }),
            ]),
        );
        members.insert(
            "entity-states.ndjson",
            ndjson(&[
                serde_json::json!({
                    "createdAt": "2026-01-01T00:00:00.000000Z",
                    "updatedAt": "2026-01-02T00:00:00.000000Z",
                    "entity": "track",
                    "entityPublicId": "00000000-0000-4000-8000-000000000103",
                    "userPublicId": "00000000-0000-4000-8000-000000000001",
                    "starred": true,
                    "hated": false,
                    "pinned": false,
                    "rating": 3,
                    "playCount": 2,
                    "lastPlayedAt": "2026-01-02T00:00:00.000000Z"
                }),
                serde_json::json!({
                    "createdAt": "2026-01-01T00:00:00.000000Z",
                    "updatedAt": "2026-01-02T00:00:00.000000Z",
                    "entity": "artist",
                    "entityPublicId": "00000000-0000-4000-8000-000000000101",
                    "userPublicId": "00000000-0000-4000-8000-000000000002",
                    "starred": false,
                    "hated": false,
                    "pinned": true,
                    "rating": 1,
                    "playCount": 0,
                    "lastPlayedAt": null
                }),
            ]),
        );
        members.insert(
            "track-plays.ndjson",
            ndjson(&[
                serde_json::json!({
                    "playedAt": "2026-11-24T21:00:00.000000Z",
                    "trackPublicId": "00000000-0000-4000-8000-000000000103",
                    "userPublicId": "00000000-0000-4000-8000-000000000001",
                    "durationSeconds": 180,
                    "completed": true
                }),
                serde_json::json!({
                    "playedAt": "2026-11-24T21:00:00.000000Z",
                    "trackPublicId": "00000000-0000-4000-8000-000000000103",
                    "userPublicId": "00000000-0000-4000-8000-000000000001",
                    "durationSeconds": 180,
                    "completed": true
                }),
            ]),
        );
        Self {
            root: Some("legacy-user-state".to_owned()),
            members,
        }
    }

    pub fn set(&mut self, member: &'static str, rows: &[Value]) {
        self.members.insert(member, ndjson(rows));
    }

    pub fn append(&mut self, member: &'static str, row: Value) {
        let mut existing = self.members.get(member).cloned().unwrap_or_default();
        existing.extend_from_slice(serde_json::to_vec(&row).unwrap().as_slice());
        existing.push(b'\n');
        self.members.insert(member, existing);
    }

    pub fn manifest(&self) -> Value {
        legacy_manifest(&self.members)
    }

    pub fn build(&self, dir: &Path) -> PathBuf {
        let manifest = serde_json::to_vec(&self.manifest()).unwrap();
        self.build_with_manifest(dir, &manifest)
    }

    pub fn build_with_manifest(&self, dir: &Path, manifest: &[u8]) -> PathBuf {
        let path = dir.join("legacy-user-state.zip");
        let mut files: Vec<(&str, &[u8])> = self
            .members
            .iter()
            .map(|(name, body)| (*name, body.as_slice()))
            .collect();
        files.push(("manifest.json", manifest));
        write_zip(&path, self.root.as_deref(), &files);
        path
    }

    pub fn build_without(&self, dir: &Path, skipped: &str) -> PathBuf {
        let path = dir.join("missing-member.zip");
        let manifest = serde_json::to_vec(&self.manifest()).unwrap();
        let mut files: Vec<(&str, &[u8])> = self
            .members
            .iter()
            .filter(|(name, _)| **name != skipped)
            .map(|(name, body)| (*name, body.as_slice()))
            .collect();
        files.push(("manifest.json", manifest.as_slice()));
        write_zip(&path, self.root.as_deref(), &files);
        path
    }
}

pub fn ndjson(rows: &[Value]) -> Vec<u8> {
    let mut out = Vec::new();
    for row in rows {
        out.extend_from_slice(&serde_json::to_vec(row).unwrap());
        out.push(b'\n');
    }
    out
}

pub fn legacy_manifest(members: &BTreeMap<&'static str, Vec<u8>>) -> Value {
    let mut checksums = serde_json::Map::new();
    let mut counts = serde_json::Map::new();
    for (name, body) in members {
        checksums.insert((*name).to_owned(), Value::String(hex_sha256(body)));
        counts.insert(
            (*name).to_owned(),
            Value::Number(
                body.split(|byte| *byte == b'\n')
                    .filter(|line| !line.iter().all(u8::is_ascii_whitespace))
                    .count()
                    .into(),
            ),
        );
    }
    serde_json::json!({
        "schemaVersion": 1,
        "generatedAt": "2026-11-24T21:01:57.081161Z",
        "generator": {"name": "melodee-legacy-user-state-export", "version": "1.0.0"},
        "source": {"facts": "synthetic", "fingerprint": hex_sha256(b"synthetic-source")},
        "referenceOnly": {
            "PlayQues": {"count": 64, "reason": "retired legacy feature"},
            "absentTables": {"count": 4, "reason": "not present in synthetic snapshot"}
        },
        "checksums": checksums,
        "counts": counts
    })
}

pub fn hex_sha256(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(data))
}
