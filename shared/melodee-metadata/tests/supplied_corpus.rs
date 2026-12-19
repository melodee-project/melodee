//! Qualification smoke tests against the supplied design corpus. These files
//! stay in `design/` and are not packaged; the maintained fixture subset carries
//! reviewed expectations for the distributable tests.

use std::fs;
use std::path::PathBuf;

use melodee_metadata::{InputRole, Outcome, ParseContext, Registry, parse_bytes};

fn corpus() -> Option<PathBuf> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../design/test-sidecar-files/02-public-logs");
    path.is_dir().then_some(path)
}

#[test]
fn supplied_eac_and_xld_layouts_are_recognized_without_claiming_unseen_versions() {
    let Some(corpus) = corpus() else {
        return;
    };
    let registry = Registry::production();
    let mut checked = 0_usize;
    for directory in ["eac", "xld"] {
        for entry in fs::read_dir(corpus.join(directory)).expect("corpus directory") {
            let entry = entry.expect("entry");
            if entry.file_type().expect("type").is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.to_ascii_lowercase().ends_with(".log") {
                continue;
            }
            let bytes = fs::read(entry.path()).expect("read sample");
            let parsed = parse_bytes(
                &registry,
                &name,
                &bytes,
                InputRole::Ordinary,
                &ParseContext::default(),
                None,
            )
            .expect("bounded sample");
            assert!(
                matches!(parsed.parser_id.as_deref(), Some("eac.log" | "xld.log")),
                "{name}: expected EAC/XLD recognition, got {:?} ({:?})",
                parsed.parser_id,
                parsed.reason_codes()
            );
            assert!(
                !matches!(
                    parsed.outcome,
                    Outcome::UnsupportedFormat | Outcome::DecodeFailed | Outcome::Malformed
                ),
                "{name}: unexpected outcome {:?} ({:?})",
                parsed.outcome,
                parsed.reason_codes()
            );
            assert!(parsed.application.is_some(), "{name}: application unknown");
            checked += 1;
        }
    }
    assert!(
        checked >= 10,
        "expected the supplied EAC/XLD samples, checked {checked}"
    );
}
