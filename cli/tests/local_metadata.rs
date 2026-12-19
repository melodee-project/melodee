//! Process-level tests for the local-only diagnostic commands.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_melodee")
}

struct Sandbox {
    _temp: tempfile::TempDir,
    home: PathBuf,
    work: PathBuf,
}

impl Sandbox {
    fn new() -> Self {
        let temp = tempfile::tempdir().expect("temp");
        let home = temp.path().join("clean-home");
        let work = temp.path().join("unrelated-cwd");
        fs::create_dir_all(&home).expect("home");
        fs::create_dir_all(&work).expect("work");
        Self {
            _temp: temp,
            home,
            work,
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        let mut command = Command::new(binary());
        command
            .args(args)
            .current_dir(&self.work)
            .env_clear()
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join("missing-config"));
        command.output().expect("execute melodee")
    }
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

const CUE: &str = "REM DATE 1981\nPERFORMER \"Example Artist\"\nTITLE \"Example Release\"\nFILE \"album.flac\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"One\"\n    PERFORMER \"Example Artist\"\n    INDEX 01 00:00:00\n  TRACK 02 AUDIO\n    TITLE \"Two\"\n    PERFORMER \"Example Artist\"\n    INDEX 01 00:12:00\n";

fn write_album(root: &Path) {
    fs::create_dir_all(root).expect("album");
    fs::write(root.join("album.cue"), CUE).expect("cue");
}

#[test]
fn both_spellings_work_for_an_unrelated_cwd_spaces_and_unicode() {
    let sandbox = Sandbox::new();
    let album = sandbox._temp.path().join("Example Album 音");
    fs::create_dir_all(&album).expect("album");
    let path = album.join("rip.cue");
    fs::write(&path, CUE).expect("cue");
    let path = path.to_string_lossy().into_owned();
    let root = sandbox.run(&["--parse-sidecar", &path]);
    let subcommand = sandbox.run(&["metadata", "parse-sidecar", &path]);
    assert_eq!(root.status.code(), Some(0), "{}", stderr(&root));
    assert_eq!(subcommand.status.code(), Some(0), "{}", stderr(&subcommand));
    let without_timing = |value: String| {
        value
            .lines()
            .filter(|line| !line.starts_with("Elapsed"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(
        without_timing(text(&root)),
        without_timing(text(&subcommand))
    );
    assert!(text(&root).starts_with("SUCCESS"));
    assert!(!text(&root).contains('\u{1b}'));
}

#[test]
fn machine_report_failure_is_available_and_strict_promotes_partial() {
    let sandbox = Sandbox::new();
    let file = sandbox.home.join("missing-index.cue");
    fs::write(&file, CUE.replace("    INDEX 01 00:12:00\n", "")).expect("cue");
    let file = file.to_string_lossy().into_owned();
    let normal = sandbox.run(&["metadata", "parse-sidecar", &file, "-o", "json"]);
    assert_eq!(normal.status.code(), Some(0), "{}", stderr(&normal));
    let value: serde_json::Value = serde_json::from_slice(&normal.stdout).expect("JSON");
    assert_eq!(value["reportVersion"], 1);
    assert_eq!(value["outcome"], "PARTIAL");
    assert!(
        !value["diagnostics"]
            .as_array()
            .expect("diagnostics")
            .is_empty()
    );
    let strict = sandbox.run(&["metadata", "parse-sidecar", &file, "--strict"]);
    assert_eq!(strict.status.code(), Some(4));
    assert!(text(&strict).starts_with("PARTIAL"));
}

#[test]
fn unsupported_unknown_parser_and_missing_input_have_distinct_exits() {
    let sandbox = Sandbox::new();
    let file = sandbox.home.join("notes.txt");
    fs::write(&file, "ordinary prose without a metadata layout\n").expect("notes");
    let file = file.to_string_lossy().into_owned();
    let unsupported = sandbox.run(&["metadata", "parse-sidecar", &file, "-o", "json"]);
    assert_eq!(unsupported.status.code(), Some(4));
    let report: serde_json::Value = serde_json::from_slice(&unsupported.stdout).expect("report");
    assert_eq!(report["outcome"], "UNSUPPORTED_FORMAT");
    assert_eq!(report["metadataAvailable"], false);

    let unknown = sandbox.run(&[
        "metadata",
        "parse-sidecar",
        &file,
        "--parser",
        "missing.parser",
    ]);
    assert_eq!(unknown.status.code(), Some(2));
    assert!(stderr(&unknown).contains("unknown parser"));

    let missing = sandbox.home.join("absent.cue");
    let missing = missing.to_string_lossy().into_owned();
    let io = sandbox.run(&["metadata", "parse-sidecar", &missing, "-o", "json"]);
    assert_eq!(io.status.code(), Some(5));
    let report: serde_json::Value = serde_json::from_slice(&io.stdout).expect("report");
    assert_eq!(report["outcome"], "IO_ERROR");
}

#[test]
fn metadata_only_output_is_valid_json_and_warnings_stay_on_stderr() {
    let sandbox = Sandbox::new();
    let file = sandbox.home.join("album.cue");
    fs::write(&file, CUE).expect("cue");
    let file = file.to_string_lossy().into_owned();
    let output = sandbox.run(&["metadata", "parse-sidecar", &file, "--show-metadata"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).expect("metadata JSON");
    assert_eq!(value["schemaVersion"], 2);
    assert_eq!(value["release"]["year"], 1981);
    assert!(stderr(&output).is_empty());

    let sfv = sandbox.home.join("checksums.sfv");
    fs::write(&sfv, "12345678 *album.flac\n").expect("sfv");
    let sfv = sfv.to_string_lossy().into_owned();
    let none = sandbox.run(&["metadata", "parse-sidecar", &sfv, "--show-metadata"]);
    assert_eq!(none.status.code(), Some(4));
    assert!(none.stdout.is_empty());
    assert!(stderr(&none).contains("No normalized metadata contribution"));
}

#[test]
fn output_never_clobbers_input_or_existing_file_and_validation_round_trips() {
    let sandbox = Sandbox::new();
    let file = sandbox.home.join("album.cue");
    fs::write(&file, CUE).expect("cue");
    let input = file.to_string_lossy().into_owned();
    let document = sandbox.home.join("preview.json");
    let document_string = document.to_string_lossy().into_owned();
    let generated = sandbox.run(&[
        "metadata",
        "parse-sidecar",
        &input,
        "--show-metadata",
        "--out",
        &document_string,
    ]);
    assert_eq!(generated.status.code(), Some(0), "{}", stderr(&generated));
    assert!(generated.stdout.is_empty());
    let bytes = fs::read(&document).expect("document");
    let value: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
    assert_eq!(value["schemaVersion"], 2);

    let validate = sandbox.run(&["metadata", "validate", &document_string, "-o", "json"]);
    assert_eq!(validate.status.code(), Some(0), "{}", stderr(&validate));
    let report: serde_json::Value = serde_json::from_slice(&validate.stdout).expect("report");
    assert_eq!(report["schemaValid"], true);
    assert_eq!(report["releaseReady"], true);

    let existing = sandbox.run(&[
        "metadata",
        "parse-sidecar",
        &input,
        "--show-metadata",
        "--out",
        &document_string,
    ]);
    assert_eq!(existing.status.code(), Some(5));
    assert_eq!(fs::read(&document).expect("unchanged"), bytes);

    let overwrite_input = sandbox.run(&[
        "metadata",
        "parse-sidecar",
        &input,
        "--show-metadata",
        "--out",
        &input,
    ]);
    assert_eq!(overwrite_input.status.code(), Some(5));
    assert_eq!(fs::read_to_string(&file).expect("input"), CUE);
}

#[test]
fn local_commands_reject_server_configuration_and_do_not_modify_the_tree() {
    let sandbox = Sandbox::new();
    let album = sandbox.home.join("Album");
    write_album(&album);
    let cue = album.join("album.cue");
    let before = fs::metadata(&cue)
        .expect("metadata")
        .modified()
        .expect("mtime");
    let input = album.to_string_lossy().into_owned();
    let output = sandbox.run(&["metadata", "inspect", &input, "-o", "json"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("report");
    assert_eq!(report["sources"][0]["parser"], "cue");
    assert_eq!(report["readiness"]["unresolvedConflicts"], 0);
    assert_eq!(
        fs::metadata(&cue)
            .expect("metadata")
            .modified()
            .expect("mtime"),
        before
    );

    let rejected = sandbox.run(&[
        "--server",
        "https://unreachable.invalid",
        "metadata",
        "parse-sidecar",
        &cue.to_string_lossy(),
    ]);
    assert_eq!(rejected.status.code(), Some(2));
    assert!(stderr(&rejected).contains("do not use profiles"));
}

#[test]
fn inspection_generation_conflict_and_scan_are_bounded_and_stable() {
    let sandbox = Sandbox::new();
    let album = sandbox.home.join("Conflict");
    write_album(&album);
    fs::write(album.join("other.json"), r#"{"year":1982}"#).expect("json");
    let input = album.to_string_lossy().into_owned();
    let inspect = sandbox.run(&["metadata", "inspect", &input, "-o", "json"]);
    assert_eq!(inspect.status.code(), Some(0), "{}", stderr(&inspect));
    let report: serde_json::Value = serde_json::from_slice(&inspect.stdout).expect("inspect");
    assert_eq!(report["readiness"]["unresolvedConflicts"], 1);
    assert_eq!(
        report["document"]["conflicts"][0]["resolution"],
        "unresolved"
    );

    let one = sandbox.run(&["metadata", "generate", &input]);
    let two = sandbox.run(&["metadata", "generate", &input]);
    assert_eq!(one.status.code(), Some(0), "{}", stderr(&one));
    assert_eq!(one.stdout, two.stdout);
    let generated: serde_json::Value = serde_json::from_slice(&one.stdout).expect("document");
    assert_eq!(generated["conflicts"][0]["resolution"], "unresolved");

    fs::write(album.join("notes.txt"), "ordinary prose\n").expect("notes");
    let scan = sandbox.run(&[
        "metadata",
        "scan",
        &input,
        "--recursive",
        "--report-unsupported",
        "-o",
        "json",
    ]);
    assert_eq!(scan.status.code(), Some(4), "{}", stderr(&scan));
    let report: serde_json::Value = serde_json::from_slice(&scan.stdout).expect("scan");
    let first = serde_json::to_string(&report).expect("stable");
    let repeat = sandbox.run(&[
        "metadata",
        "scan",
        &input,
        "--recursive",
        "--report-unsupported",
        "-o",
        "json",
    ]);
    let second = serde_json::from_slice::<serde_json::Value>(&repeat.stdout).expect("scan");
    assert_eq!(first, serde_json::to_string(&second).expect("stable"));
    assert!(
        report["unsupported"]
            .as_array()
            .is_some_and(|items| !items.is_empty())
    );
}

#[test]
fn verbose_explain_and_forced_parser_show_actual_decision_evidence() {
    let sandbox = Sandbox::new();
    let file = sandbox.home.join("album.cue");
    fs::write(&file, CUE).expect("cue");
    let input = file.to_string_lossy().into_owned();
    let explained = sandbox.run(&[
        "metadata",
        "parse-sidecar",
        &input,
        "--verbose",
        "--explain",
    ]);
    assert_eq!(explained.status.code(), Some(0), "{}", stderr(&explained));
    let text = text(&explained);
    assert!(text.contains("Candidates"));
    assert!(text.contains("Decision trace"));
    assert!(text.contains("FIELD_WINNER"));

    let forced = sandbox.run(&[
        "metadata",
        "parse-sidecar",
        &input,
        "--parser",
        "generic.log",
        "-o",
        "json",
    ]);
    assert_eq!(forced.status.code(), Some(4));
    let report: serde_json::Value = serde_json::from_slice(&forced.stdout).expect("report");
    assert_eq!(report["parser"]["id"], "generic.log");
    assert_eq!(report["parser"]["forced"], true);
    assert!(
        report["parser"]["rationale"]
            .as_str()
            .is_some_and(|value| value.contains("normal detection selected cue"))
    );
    assert!(report["reasonCodes"].as_array().is_some_and(|codes| {
        codes
            .iter()
            .any(|code| code == "PARSER_FORCED_INCOMPATIBLE")
    }));
}

#[test]
fn parser_inventory_reports_registered_ids_and_unknown_show_is_usage() {
    let sandbox = Sandbox::new();
    let list = sandbox.run(&["metadata", "parsers", "list", "-o", "json"]);
    assert_eq!(list.status.code(), Some(0));
    let value: serde_json::Value = serde_json::from_slice(&list.stdout).expect("inventory");
    let ids: Vec<_> = value["parsers"]
        .as_array()
        .expect("parsers")
        .iter()
        .filter_map(|parser| parser["id"].as_str())
        .collect();
    assert!(ids.contains(&"eac.log"));
    assert!(ids.contains(&"generic.log"));
    assert!(ids.contains(&"cue"));
    let show = sandbox.run(&["metadata", "parsers", "show", "eac.log"]);
    assert_eq!(show.status.code(), Some(0));
    assert!(text(&show).contains("Exact Audio Copy"));
    let unknown = sandbox.run(&["metadata", "parsers", "show", "nope"]);
    assert_eq!(unknown.status.code(), Some(2));
}
