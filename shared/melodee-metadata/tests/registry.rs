use std::sync::Arc;

use melodee_metadata::{
    Capability, Detection, EngineError, InputRole, MetadataParser, ParseContext, ParseOutput,
    ParserDescriptor, ParserInput, Registry, Structure, parse_bytes,
};

static CAPS: [Capability; 1] = [Capability::Metadata];
static EXT: [&str; 1] = ["test"];
static APPS: [&str; 1] = ["synthetic test app"];
static VERSIONS: [&str; 1] = ["1"];
static FIELDS: [&str; 1] = ["title"];
static D1: ParserDescriptor = ParserDescriptor {
    id: "test.one",
    family: "test",
    description: "test",
    extensions: &EXT,
    applications: &APPS,
    supported_versions: &VERSIONS,
    fields: &FIELDS,
    capabilities: &CAPS,
    priority: 10,
    fallback: false,
};
static D2: ParserDescriptor = ParserDescriptor {
    id: "test.two",
    family: "test",
    description: "test",
    extensions: &EXT,
    applications: &APPS,
    supported_versions: &VERSIONS,
    fields: &FIELDS,
    capabilities: &CAPS,
    priority: 10,
    fallback: false,
};

#[derive(Clone, Copy)]
struct One;
#[derive(Clone, Copy)]
struct Two;

impl MetadataParser for One {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &D1
    }
    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        if input.text.contains("AMBIGUOUS") {
            Detection::strong("test app", None, true, 100, "marker")
        } else {
            Detection::absent()
        }
    }
    fn parse(&self, _input: &ParserInput<'_>, _context: &ParseContext<'_>) -> ParseOutput {
        ParseOutput {
            structure: Structure::None,
            ..ParseOutput::default()
        }
    }
}

impl MetadataParser for Two {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &D2
    }
    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        if input.text.contains("AMBIGUOUS") {
            Detection::strong("test app", None, true, 100, "marker")
        } else {
            Detection::absent()
        }
    }
    fn parse(&self, _input: &ParserInput<'_>, _context: &ParseContext<'_>) -> ParseOutput {
        ParseOutput::default()
    }
}

#[test]
fn duplicate_ids_fail() {
    let result = Registry::new(vec![Arc::new(One), Arc::new(One)]);
    assert!(result.is_err());
}

#[test]
fn ambiguous_equal_evidence_is_not_order_dependent() {
    let forward = Registry::new(vec![Arc::new(One), Arc::new(Two)]).expect("registry");
    let reverse = Registry::new(vec![Arc::new(Two), Arc::new(One)]).expect("registry");
    let input = melodee_metadata::ParserInput {
        name: "x.test",
        extension: "test",
        text: "AMBIGUOUS",
        role: InputRole::Ordinary,
    };
    let left = forward.select(&input);
    let right = reverse.select(&input);
    assert!(left.ambiguous);
    assert!(right.ambiguous);
    assert_eq!(left.selected, right.selected);
    assert_eq!(left.candidates.len(), 2);
}

#[test]
fn production_selection_uses_content_not_misleading_extension() {
    let registry = Registry::production();
    let input = melodee_metadata::ParserInput {
        name: "looks-like-text.txt",
        extension: "txt",
        text: "Exact Audio Copy V1.6 from 23. October 2020\nUnknown Artist / Unknown Title\nTrack 1\n Title: One\n",
        role: InputRole::Ordinary,
    };
    let selected = registry.select(&input);
    assert_eq!(selected.selected.as_deref(), Some("eac.log"));
}

#[test]
fn forcing_records_normal_detection_and_unknown_ids_fail() {
    let registry = Registry::production();
    let input = melodee_metadata::ParserInput {
        name: "rip.txt",
        extension: "txt",
        text: "Exact Audio Copy V1.6 from 23. October 2020\nUnknown Artist / Unknown Title\nTrack 1\n Title: One\n",
        role: InputRole::Ordinary,
    };
    let forced = registry.force(&input, "generic.log").expect("force");
    assert!(forced.forced);
    assert_eq!(forced.selected.as_deref(), Some("generic.log"));
    let error = parse_bytes(
        &registry,
        "rip.txt",
        input.text.as_bytes(),
        InputRole::Ordinary,
        &ParseContext::default(),
        Some("missing.parser"),
    )
    .expect_err("unknown parser");
    assert!(matches!(error, EngineError::UnknownParser(_)));
}
