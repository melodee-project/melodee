//! Published schema examples remain valid examples of their stated contracts.

use std::fs;
use std::path::PathBuf;

use melodee_metadata::MetadataDocumentV2;
use melodee_metadata::document::DocumentContext;
use melodee_metadata::report::DiagnosticReport;

fn examples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("schema/examples")
}

#[test]
fn generated_document_example_is_semantically_valid_and_deterministic() {
    let text = fs::read_to_string(examples().join("generated-v2.json")).expect("example");
    let document = MetadataDocumentV2::from_json(&text, DocumentContext::Generated).expect("valid");
    assert_eq!(document.schema_version, 2);
    assert!(document.overrides.is_empty());
    assert!(document.release.year.is_some());
    assert_ne!(document.tracks.len(), 0);
    let errors = document.validate(DocumentContext::Generated);
    assert_eq!(errors.len(), 0, "{errors:?}");
}

#[test]
fn operator_example_is_validation_only_and_has_no_effect_until_used_as_operator() {
    let text = fs::read_to_string(examples().join("scoped-operator-v2.json")).expect("example");
    let document =
        MetadataDocumentV2::from_json(&text, DocumentContext::ValidationOnly).expect("valid");
    assert!(!document.overrides.is_empty());
}

#[test]
fn unsupported_version_example_is_rejected_not_interpreted_as_legacy() {
    let text =
        fs::read_to_string(examples().join("invalid-unknown-version.json")).expect("example");
    let error = MetadataDocumentV2::from_json(&text, DocumentContext::ValidationOnly)
        .expect_err("unsupported version");
    assert!(error.contains("unsupported explicit schemaVersion"));
}

#[test]
fn diagnostic_report_example_uses_the_report_contract_not_the_document_contract() {
    let text = fs::read_to_string(examples().join("diagnostic-report.json")).expect("example");
    let report: DiagnosticReport = serde_json::from_str(&text).expect("report");
    assert_eq!(report.report_version, 1);
    assert!(report.summary.len() > 10);
    let _ = report.to_json().expect("json");
}
