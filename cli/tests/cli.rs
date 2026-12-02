use serde_json::Value;
use std::{
    io::{Read, Write},
    net::TcpListener,
    process::{Command, Output},
    thread,
    time::{Duration, Instant},
};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_melodee"))
        .args(args)
        .output()
        .unwrap()
}
fn json_stdout(output: &Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn profile_flow_uses_explicit_config() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let file = path.to_str().unwrap();
    let out = run(&[
        "--config",
        file,
        "-o",
        "json",
        "profile",
        "add",
        "dev",
        "--url",
        "http://localhost:3000",
    ]);
    assert_eq!(json_stdout(&out)["active"], "dev");
    let out = run(&[
        "--config",
        file,
        "-o",
        "json",
        "profile",
        "add",
        "prod",
        "--url",
        "https://example.test",
    ]);
    assert_eq!(json_stdout(&out)["active"], "dev");
    let out = run(&["--config", file, "-o", "json", "profile", "use", "prod"]);
    assert_eq!(json_stdout(&out)["active"], "prod");
    let out = run(&["--config", file, "-o", "json", "profile", "show"]);
    assert_eq!(json_stdout(&out)["profile"]["url"], "https://example.test/");
}

// Actual local HTTP, no production service or invented native endpoints.
fn health_response(status: &str, content_type: &str, body: &str) -> Output {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let server = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(8);
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline =>
                {
                    thread::sleep(Duration::from_millis(10))
                }
                Err(e) => panic!("mock server accept failed: {e}"),
            }
        };
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        stream
            .set_write_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut headers = Vec::new();
        let mut buf = [0u8; 1024];
        while !headers.ends_with(b"\r\n\r\n") && headers.len() < 16384 {
            let len = stream.read(&mut buf).unwrap();
            assert!(len > 0);
            headers.extend_from_slice(&buf[..len]);
        }
        assert!(headers.starts_with(b"GET /healthz HTTP/1.1\r\n"));
        assert!(
            !String::from_utf8_lossy(&headers)
                .to_ascii_lowercase()
                .contains("authorization:")
        );
        stream.write_all(response.as_bytes()).unwrap();
    });
    let url = format!("http://{addr}");
    let out = run(&[
        "--server",
        &url,
        "--timeout-secs",
        "3",
        "-o",
        "json",
        "server",
        "health",
    ]);
    server.join().unwrap();
    out
}
#[test]
fn verified_health_contract_is_not_readiness() {
    let out = health_response(
        "200 OK",
        "application/json",
        r#"{"status":"ok","service":"melodee-api","version":"0.0.0"}"#,
    );
    let value = json_stdout(&out);
    assert_eq!(value["readiness_verified"], false);
    assert_eq!(value["version"], "0.0.0");
}
#[test]
fn rejects_changed_contract_and_http_error() {
    for (status, body, code) in [
        (
            "200 OK",
            r#"{"status":"ok","service":"wrong","version":"0"}"#,
            7,
        ),
        ("503 Service Unavailable", r#"{"secret":"do-not-echo"}"#, 6),
    ] {
        let out = health_response(status, "application/json", body);
        assert_eq!(out.status.code(), Some(code));
        assert!(out.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&out.stderr).contains("do-not-echo"));
    }
}
#[test]
fn additive_liveness_fields_are_ignored() {
    let out = health_response(
        "200 OK",
        "application/json",
        r#"{"status":"ok","service":"melodee-api","version":"0","futureAdditive":true}"#,
    );
    let value = json_stdout(&out);
    assert_eq!(value["version"], "0");
}

#[test]
fn rejects_untrusted_content_type() {
    let out = health_response(
        "200 OK",
        "text/html",
        r#"{"status":"ok","service":"melodee-api","version":"0"}"#,
    );
    assert_eq!(out.status.code(), Some(7));
}
#[test]
fn local_validation_has_no_config_side_effects() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("unused.toml");
    let file = dir.path().join("playlist.json");
    std::fs::write(&file, r#"{"schema_version":1,"kind":"static","name":"Demo","entries":[{"artist":"A","title":"This is \"SPECIAL\""},{"artist":"A","title":"This is \"SPECIAL\""}]}"#).unwrap();
    let out = run(&[
        "--config",
        config.to_str().unwrap(),
        "-o",
        "json",
        "playlist",
        "validate",
        file.to_str().unwrap(),
    ]);
    let report = json_stdout(&out);
    assert_eq!(report["summary"]["entry_count"], 2);
    assert_eq!(report["server_mutated"], false);
    assert!(!config.exists());
}
#[test]
fn rejects_unknown_draft_fields() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("concert.json");
    std::fs::write(
        &file,
        r#"{"schema_version":1,"name":"Demo","entries":[],"token":"secret-not-for-output"}"#,
    )
    .unwrap();
    let out = run(&["-o", "json", "concert", "validate", file.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(4));
    assert!(!String::from_utf8_lossy(&out.stderr).contains("secret-not-for-output"));
}

#[test]
fn historical_mql_is_inspected_without_execution() {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/docs/examples/legacy-mql.json");
    let out = run(&["-o", "json", "mql", "inspect", file]);
    let report = json_stdout(&out);
    assert_eq!(report["format"], "legacy_mql_wrapper_v2");
    assert_eq!(report["grammar_validated"], false);
    assert_eq!(report["query_executed"], false);
}

fn make_zip(path: &std::path::Path, entries: &[(&str, &str)]) {
    let file = std::fs::File::create(path).unwrap();
    let mut writer = zip::ZipWriter::new(file);
    for (name, body) in entries {
        writer
            .start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(body.as_bytes()).unwrap();
    }
    writer.finish().unwrap();
}

#[test]
fn archive_inspection_is_read_only_and_explicitly_unverified() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("sample.zip");
    make_zip(
        &file,
        &[
            ("manifest.json", "{}"),
            ("users.ndjson", "{\"credential\":\"do-not-echo\"}\n"),
            ("entity-states.ndjson", "{}\n{}\n"),
        ],
    );
    let before = std::fs::read(&file).unwrap();
    let out = run(&["-o", "json", "legacy", "inspect", file.to_str().unwrap()]);
    let value = json_stdout(&out);
    assert_eq!(value["member_rows"]["entity-states.ndjson"], 2);
    assert_eq!(value["manifest_checksums_verified"], false);
    assert_eq!(value["credentials_imported"], false);
    assert!(!String::from_utf8_lossy(&out.stdout).contains("do-not-echo"));
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn archive_rejects_unexpected_member() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("sample.zip");
    make_zip(&file, &[("manifest.json", "{}"), ("unexpected.txt", "no")]);
    let out = run(&["-o", "json", "legacy", "inspect", file.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(4));
}
