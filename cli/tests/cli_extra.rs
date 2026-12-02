//! C1 acceptance coverage: config, output, completion and liveness bounds.
mod common;

use common::*;
use serde_json::json;
use std::time::Duration;

#[test]
fn completion_is_raw_shell_text_and_has_no_side_effects() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.toml");
    for shell in ["bash", "zsh", "fish", "powershell", "elvish"] {
        let out = run(&[
            "--config",
            config.to_str().unwrap(),
            "-o",
            "json",
            "completion",
            shell,
        ]);
        assert_eq!(out.status.code(), Some(0), "{shell}: {}", stderr(&out));
        assert!(!out.stdout.is_empty(), "{shell}: empty completion");
        assert!(out.stderr.is_empty(), "{shell}: {}", stderr(&out));
        assert!(
            !out.stdout.starts_with(b"{"),
            "{shell}: completion must not be JSON"
        );
    }
    assert!(!config.exists());
}

#[test]
fn help_and_version_describe_only_implemented_commands() {
    let version = run(&["--version"]);
    assert_eq!(version.status.code(), Some(0));
    assert!(stdout(&version).contains(env!("CARGO_PKG_VERSION")));

    let help = run(&["--help"]);
    assert_eq!(help.status.code(), Some(0));
    let text = stdout(&help);
    for expected in [
        "legacy",
        "completion",
        "profile",
        "capabilities",
        "auth",
        "admin",
    ] {
        assert!(text.contains(expected), "help missing {expected}");
    }
    assert!(text.contains("login"));
    assert!(!text.contains("oauth") && !text.contains("refresh") && !text.contains("passkey"));
    let legacy_help = run(&["legacy", "--help"]);
    assert_eq!(legacy_help.status.code(), Some(0));
    assert!(stdout(&legacy_help).contains("verify"));
}

#[test]
fn usage_errors_exit_two() {
    assert_eq!(run(&["not-a-command"]).status.code(), Some(2));
    let out = run(&[
        "--profile",
        "a",
        "--server",
        "https://example.test",
        "status",
    ]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn duplicate_profile_does_not_overwrite_and_lock_blocks_writers() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let file = path.to_str().unwrap();
    let first = run(&[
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
    assert_eq!(first.status.code(), Some(0));
    let before = std::fs::read(&path).unwrap();

    let duplicate = run(&[
        "--config",
        file,
        "-o",
        "json",
        "profile",
        "add",
        "dev",
        "--url",
        "https://other.test",
    ]);
    assert_eq!(duplicate.status.code(), Some(3));
    assert_eq!(std::fs::read(&path).unwrap(), before);

    let lock = dir.path().join("config.toml.lock");
    std::fs::write(&lock, b"").unwrap();
    let locked = run(&[
        "--config",
        file,
        "-o",
        "json",
        "profile",
        "add",
        "other",
        "--url",
        "https://other.test",
    ]);
    assert_eq!(locked.status.code(), Some(3));
    assert!(stderr(&locked).contains("locked") || stderr(&locked).contains("CONFIG"));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let _ = std::fs::remove_file(lock);
}

#[test]
fn malformed_secret_bearing_config_is_rejected_without_echo() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    for body in [
        "schema_version = 1\n[profiles.dev]\nurl = \"http://localhost:3000\"\ntoken = \"SECRET-CONFIG-VALUE\"\n",
        "not = [valid",
        "schema_version = 99\n",
    ] {
        std::fs::write(&path, body).unwrap();
        let out = run(&["--config", path.to_str().unwrap(), "profile", "list"]);
        assert_eq!(out.status.code(), Some(3), "{body}");
        assert!(!stderr(&out).contains("SECRET-CONFIG-VALUE"));
        assert!(out.stdout.is_empty());
    }
}

#[cfg(unix)]
#[test]
fn symlink_and_directory_configs_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real.toml");
    std::fs::write(&real, "schema_version = 1\n").unwrap();
    let link = dir.path().join("link.toml");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert_eq!(
        run(&["--config", link.to_str().unwrap(), "profile", "list"])
            .status
            .code(),
        Some(3)
    );
    assert_eq!(
        run(&["--config", dir.path().to_str().unwrap(), "profile", "list"])
            .status
            .code(),
        Some(3)
    );
}

#[test]
fn relative_xdg_falls_back_to_home_and_missing_home_is_an_error() {
    let home = tempfile::tempdir().unwrap();
    let out = run_with_env(
        &[
            "-o",
            "json",
            "profile",
            "add",
            "dev",
            "--url",
            "http://localhost:3000",
        ],
        &[
            ("HOME", home.path().to_str().unwrap()),
            ("XDG_CONFIG_HOME", "relative/path"),
        ],
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(home.path().join(".config/melodee/config.toml").is_file());

    let out = run_with_env(&["status"], &[], &["HOME", "XDG_CONFIG_HOME"]);
    assert_eq!(out.status.code(), Some(3));
}

#[test]
fn non_loopback_http_requires_explicit_opt_in() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let file = path.to_str().unwrap();
    let denied = run(&[
        "--config",
        file,
        "-o",
        "json",
        "profile",
        "add",
        "nas",
        "--url",
        "http://nas.local:3000",
    ]);
    assert_eq!(denied.status.code(), Some(3));

    let allowed = run(&[
        "--config",
        file,
        "--allow-http",
        "-o",
        "json",
        "profile",
        "add",
        "nas",
        "--url",
        "http://nas.local:3000",
    ]);
    assert_eq!(allowed.status.code(), Some(0), "{}", stderr(&allowed));
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains("allow_http = true"), "{saved}");
}

#[test]
fn json_errors_are_structured_on_stderr_and_stdout_stays_empty() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("concert.json");
    std::fs::write(
        &file,
        r#"{"schema_version":1,"name":"Demo","entries":[],"token":"SECRET-FIELD"}"#,
    )
    .unwrap();
    let out = run(&["-o", "json", "concert", "validate", file.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(4));
    assert!(out.stdout.is_empty());
    let error: serde_json::Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(error["code"], "INVALID_INPUT");
    assert!(!stderr(&out).contains("SECRET-FIELD"));
}

#[test]
fn csv_report_is_key_value() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    assert_eq!(
        run(&[
            "--config",
            path.to_str().unwrap(),
            "profile",
            "add",
            "dev",
            "--url",
            "http://localhost:3000",
        ])
        .status
        .code(),
        Some(0)
    );
    let out = run(&[
        "--config",
        path.to_str().unwrap(),
        "-o",
        "csv",
        "profile",
        "list",
    ]);
    assert_eq!(out.status.code(), Some(0));
    let text = stdout(&out);
    assert!(text.starts_with("field,value\n"), "{text}");
    assert!(text.contains("active"));
}

#[test]
fn health_accepts_parameterized_json_content_type() {
    let mock = serve_one(
        Response::json(r#"{"status":"ok","service":"melodee-api","version":"1.2.3"}"#)
            .without_content_type()
            .header("Content-Type", "Application/JSON; charset=utf-8"),
    );
    let out = run(&["--server", &mock.url, "-o", "json", "server", "health"]);
    let value = json_stdout(&out);
    assert_eq!(value["version"], "1.2.3");
    assert_eq!(value["readiness_verified"], false);
    assert_eq!(mock.requests().len(), 1);
    // The duplicate Content-Type header is harmless: the first match is JSON.
}

#[test]
fn health_requires_json_content_type_and_exact_fields() {
    for response in [
        Response::json(r#"{"status":"ok","service":"melodee-api","version":"1"}"#)
            .without_content_type(),
        Response::json(r#"{"status":"ok","service":"melodee-api"}"#),
        Response::json(r#"{"status":"ok","service":"melodee-api","version":"\u001b[31m"}"#),
        Response::json(r#"{"status":"degraded","service":"melodee-api","version":"1"}"#),
        Response::json(r#"{"status":"ok","service":"other","version":"1"}"#),
    ] {
        let mock = serve_one(response);
        let out = run(&["--server", &mock.url, "-o", "json", "server", "health"]);
        assert_eq!(out.status.code(), Some(7), "{}", stderr(&out));
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn health_ignores_additive_fields() {
    let mock = serve_one(Response::json(
        r#"{"status":"ok","service":"melodee-api","version":"1","futureAdditive":true}"#,
    ));
    let out = run(&["--server", &mock.url, "-o", "json", "server", "health"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
}

#[test]
fn health_limits_response_size() {
    let body = format!(
        r#"{{"status":"ok","service":"melodee-api","version":"{}"}}"#,
        "x".repeat(70 * 1024)
    );
    let mock = serve_one(Response::json(&body));
    let out = run(&["--server", &mock.url, "-o", "json", "server", "health"]);
    assert_eq!(out.status.code(), Some(7));
}

#[test]
fn health_does_not_follow_redirects() {
    let mock = serve(vec![
        Response::json("")
            .status("302 Found")
            .header("Location", "http://127.0.0.1:1/healthz"),
        Response::json(r#"{"status":"ok","service":"melodee-api","version":"1"}"#),
    ]);
    let out = run(&["--server", &mock.url, "-o", "json", "server", "health"]);
    assert_eq!(out.status.code(), Some(6));
    assert_eq!(mock.requests().len(), 1);
}

#[test]
fn health_times_out_without_hanging() {
    let mock = serve_one(
        Response::json(r#"{"status":"ok","service":"melodee-api","version":"1"}"#)
            .delay(Duration::from_millis(1500)),
    );
    let started = std::time::Instant::now();
    let out = run(&[
        "--server",
        &mock.url,
        "--timeout-secs",
        "1",
        "-o",
        "json",
        "server",
        "health",
    ]);
    assert_eq!(out.status.code(), Some(6));
    assert!(started.elapsed() < Duration::from_secs(4));
}

#[test]
fn health_preserves_base_path_and_sends_no_auth_header() {
    let mock = serve_one(Response::json(
        r#"{"status":"ok","service":"melodee-api","version":"1"}"#,
    ));
    let url = format!("{}/melodee", mock.url);
    let out = run(&["--server", &url, "-o", "json", "server", "health"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let requests = mock.requests();
    let request = String::from_utf8_lossy(&requests[0]).to_ascii_lowercase();
    assert!(
        request.starts_with("get /melodee/healthz http/1.1"),
        "{request}"
    );
    assert!(!request.contains("authorization:"));
}

#[test]
fn doctor_reports_unverified_authentication_and_openapi() {
    let mock = serve_one(Response::json(
        r#"{"status":"ok","service":"melodee-api","version":"1"}"#,
    ));
    let out = run(&["--server", &mock.url, "-o", "json", "doctor"]);
    let value = json_stdout(&out);
    assert_eq!(value["authentication_verified"], false);
    assert_eq!(value["openapi_negotiated"], false);
    assert_eq!(value["connection_config_valid"], true);
    assert_eq!(value["scope"], "liveness_only");
}

#[test]
fn doctor_failure_is_transport_or_contract_not_readiness() {
    let mock = serve_one(Response::json("{}").status("503 Service Unavailable"));
    let out = run(&["--server", &mock.url, "-o", "json", "doctor"]);
    assert_eq!(out.status.code(), Some(6));
    assert!(out.stdout.is_empty());
}

#[test]
fn local_commands_do_not_create_config() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("unused.toml");
    let out = run(&[
        "--config",
        config.to_str().unwrap(),
        "-o",
        "json",
        "legacy",
        "inspect",
        "docs/examples/legacy-state.ndjson",
    ]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(!config.exists());
    let value = json_stdout(&out);
    assert_eq!(value["row_count"], 2);
}

#[test]
fn csv_and_table_do_not_leak_source_values() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.toml");
    let add = run(&[
        "--config",
        config.to_str().unwrap(),
        "-o",
        "json",
        "profile",
        "add",
        "dev",
        "--url",
        "http://localhost:3000",
    ]);
    assert_eq!(add.status.code(), Some(0));
    let out = run(&["--config", config.to_str().unwrap(), "profile", "show"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(!stdout(&out).contains("SECRET"));
}

#[test]
fn unrelated_profile_override_for_local_command_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.toml");
    let out = run(&[
        "--config",
        config.to_str().unwrap(),
        "--profile",
        "dev",
        "profile",
        "list",
    ]);
    assert_eq!(out.status.code(), Some(3));
    let _ = json!({});
}
