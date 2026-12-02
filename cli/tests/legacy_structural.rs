//! C2A acceptance coverage: bounded, read-only structural archive inspection.
mod common;

use common::*;

fn manifest() -> &'static [u8] {
    b"{}"
}

fn simple_zip(dir: &tempfile::TempDir, root: Option<&str>) -> std::path::PathBuf {
    let path = dir.path().join("sample.zip");
    write_zip(
        &path,
        root,
        &[
            ("manifest.json", manifest()),
            ("users.ndjson", b"{\"credential\":\"SECRET-ARCHIVE\"}\n"),
            ("entity-states.ndjson", b"{}\n{}\n"),
        ],
    );
    path
}

#[test]
fn json_object_array_and_invalid_shapes() {
    let dir = tempfile::tempdir().unwrap();
    let object = dir.path().join("one.json");
    std::fs::write(&object, "{}").unwrap();
    assert_eq!(
        json_stdout(&run(&[
            "-o",
            "json",
            "legacy",
            "inspect",
            object.to_str().unwrap()
        ]))["row_count"],
        1
    );
    let array = dir.path().join("two.json");
    std::fs::write(&array, "[{},{}]").unwrap();
    assert_eq!(
        json_stdout(&run(&[
            "-o",
            "json",
            "legacy",
            "inspect",
            array.to_str().unwrap()
        ]))["row_count"],
        2
    );
    let mixed = dir.path().join("mixed.json");
    std::fs::write(&mixed, "[{},1]").unwrap();
    assert_eq!(
        run(&["-o", "json", "legacy", "inspect", mixed.to_str().unwrap()])
            .status
            .code(),
        Some(4)
    );
}

#[test]
fn ndjson_rejects_malformed_rows_and_oversized_lines() {
    let dir = tempfile::tempdir().unwrap();
    let blank = dir.path().join("blank.ndjson");
    std::fs::write(&blank, "{}\n\n  \n{}\n").unwrap();
    assert_eq!(
        json_stdout(&run(&[
            "-o",
            "json",
            "legacy",
            "inspect",
            blank.to_str().unwrap()
        ]))["row_count"],
        2
    );
    let invalid = dir.path().join("invalid.ndjson");
    std::fs::write(&invalid, "{}\nnot-json\n").unwrap();
    let out = run(&["-o", "json", "legacy", "inspect", invalid.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(4));
    assert!(!stderr(&out).contains("not-json"));

    let oversized = dir.path().join("oversized.ndjson");
    let mut line = vec![b'{'];
    line.resize(1024 * 1024 + 10, b' ');
    line.push(b'}');
    std::fs::write(&oversized, line).unwrap();
    assert_eq!(
        run(&[
            "-o",
            "json",
            "legacy",
            "inspect",
            oversized.to_str().unwrap()
        ])
        .status
        .code(),
        Some(4)
    );
}

#[test]
fn flat_and_single_root_archives_are_accepted() {
    let dir = tempfile::tempdir().unwrap();
    for (tag, root) in [
        ("flat.zip", None),
        ("rooted.zip", Some("legacy-user-state")),
    ] {
        let path = dir.path().join(tag);
        write_zip(
            &path,
            root,
            &[
                ("manifest.json", manifest()),
                ("users.ndjson", b"{}\n"),
                ("entity-states.ndjson", b"{}\n{}\n{}\n"),
            ],
        );
        let report = json_stdout(&run(&[
            "-o",
            "json",
            "legacy",
            "inspect",
            path.to_str().unwrap(),
        ]));
        assert_eq!(report["member_rows"]["entity-states.ndjson"], 3, "{tag}");
        assert_eq!(report["manifest_checksums_verified"], false);
        assert_eq!(report["credentials_imported"], false);
    }
}

#[test]
fn unsafe_and_unknown_members_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    for (tag, name, root) in [
        ("traversal.zip", "../evil.ndjson", None),
        ("absolute.zip", "/evil.ndjson", None),
        ("unknown.zip", "unexpected.txt", None),
        ("nested.zip", "root/sub/manifest.json", None),
    ] {
        let path = dir.path().join(tag);
        write_zip(&path, root, &[("manifest.json", manifest()), (name, b"{}")]);
        let out = run(&["-o", "json", "legacy", "inspect", path.to_str().unwrap()]);
        assert_eq!(out.status.code(), Some(4), "{tag}: {}", stderr(&out));
    }
}

#[test]
fn symlink_and_duplicate_members_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let symlink = dir.path().join("symlink.zip");
    write_zip_with_symlink(
        &symlink,
        None,
        &[("manifest.json", manifest())],
        "users.ndjson",
    );
    let out = run(&["-o", "json", "legacy", "inspect", symlink.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(4), "{}", stderr(&out));

    let duplicate = dir.path().join("duplicate.zip");
    write_raw_zip(
        &duplicate,
        &[
            ("manifest.json", manifest()),
            ("users.ndjson", b"{}\n"),
            ("users.ndjson", b"{}\n"),
        ],
    );
    let out = run(&[
        "-o",
        "json",
        "legacy",
        "inspect",
        duplicate.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(4), "{}", stderr(&out));
}

#[test]
fn archive_with_extra_directory_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("extra-dir.zip");
    write_zip_with_directory(&path, None, &[("manifest.json", manifest())], "sub/");
    let out = run(&["-o", "json", "legacy", "inspect", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(4));
}

#[test]
fn inspection_is_read_only_and_does_not_echo_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let path = simple_zip(&dir, None);
    let before = std::fs::read(&path).unwrap();
    let entries_before = std::fs::read_dir(dir.path()).unwrap().count();
    let out = run(&["-o", "json", "legacy", "inspect", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(!stdout(&out).contains("SECRET-ARCHIVE"));
    assert!(!stderr(&out).contains("SECRET-ARCHIVE"));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(
        std::fs::read_dir(dir.path()).unwrap().count(),
        entries_before
    );
}

#[test]
fn missing_manifest_is_reported_as_invalid() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("no-manifest.zip");
    write_zip(&path, None, &[("users.ndjson", b"{}\n")]);
    let out = run(&["-o", "json", "legacy", "inspect", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(4));
}
