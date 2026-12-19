//! Immutable parser registry and evidence-ranked selection.

use std::collections::HashSet;
use std::sync::Arc;

use crate::model::{Detection, MetadataParser, ParserDescriptor, ParserInput};
use crate::parsers::{
    AccurateRipParser, ChecksumParser, CueParser, CuetoolsLogParser, DbpowerampLogParser,
    EacLogParser, EzcdLogParser, FfmetadataParser, FfpParser, GenericLogParser, JsonParser,
    LrcParser, M3uParser, NfoParser, PlsParser, QualityTextParser, SfvParser, TocParser,
    WhipperLogParser, XldLogParser, XspfParser,
};

/// A parser rejected or selected during one discovery decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub id: String,
    pub family: String,
    pub score: u8,
    pub application: Option<String>,
    pub version: Option<String>,
    pub supported_version: bool,
    pub reason: String,
}

/// Stable selection decision, independent of registration order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    pub selected: Option<String>,
    pub application: Option<String>,
    pub version: Option<String>,
    pub supported_version: bool,
    pub ambiguous: bool,
    pub forced: bool,
    pub candidates: Vec<Candidate>,
    pub rejected: Vec<String>,
    pub reason: String,
}

/// Registry construction failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryError {
    DuplicateId(String),
    Empty,
}

impl std::fmt::Display for RegistryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DuplicateId(id) => write!(f, "duplicate parser id {id:?}"),
            Self::Empty => f.write_str("parser registry is empty"),
        }
    }
}
impl std::error::Error for RegistryError {}

/// Immutable set of parsers. Built explicitly by each executable or test.
#[derive(Clone)]
pub struct Registry {
    parsers: Vec<Arc<dyn MetadataParser>>,
}

impl std::fmt::Debug for Registry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Registry")
            .field("ids", &self.ids())
            .finish()
    }
}

impl Registry {
    /// Construct a registry, rejecting duplicate stable IDs.
    ///
    /// # Errors
    /// Returns [`RegistryError`] for duplicates or an empty set.
    pub fn new(parsers: Vec<Arc<dyn MetadataParser>>) -> Result<Self, RegistryError> {
        let mut ids = HashSet::new();
        for parser in &parsers {
            let id = parser.descriptor().id;
            if !ids.insert(id) {
                return Err(RegistryError::DuplicateId(id.to_owned()));
            }
        }
        if parsers.is_empty() {
            return Err(RegistryError::Empty);
        }
        Ok(Self { parsers })
    }

    /// The shipped parser inventory.
    ///
    /// Test-only parsers are never included here. They are supplied with
    /// [`Registry::new`] by tests.
    #[must_use]
    pub fn production() -> Self {
        let parsers: Vec<Arc<dyn MetadataParser>> = vec![
            Arc::new(CueParser),
            Arc::new(TocParser),
            Arc::new(JsonParser),
            Arc::new(NfoParser),
            Arc::new(FfmetadataParser),
            Arc::new(LrcParser),
            Arc::new(M3uParser),
            Arc::new(PlsParser),
            Arc::new(XspfParser),
            Arc::new(EacLogParser),
            Arc::new(XldLogParser),
            Arc::new(EzcdLogParser),
            Arc::new(WhipperLogParser),
            Arc::new(DbpowerampLogParser),
            Arc::new(CuetoolsLogParser),
            Arc::new(QualityTextParser),
            Arc::new(SfvParser),
            Arc::new(ChecksumParser),
            Arc::new(FfpParser),
            Arc::new(AccurateRipParser),
            Arc::new(GenericLogParser),
        ];
        Self { parsers }
    }

    /// Descriptors in stable ID order.
    #[must_use]
    pub fn inventory(&self) -> Vec<&'static ParserDescriptor> {
        let mut descriptors: Vec<_> = self
            .parsers
            .iter()
            .map(|parser| parser.descriptor())
            .collect();
        descriptors.sort_by_key(|descriptor| descriptor.id);
        descriptors
    }

    /// Parser IDs in stable order.
    #[must_use]
    pub fn ids(&self) -> Vec<&'static str> {
        self.inventory()
            .into_iter()
            .map(|descriptor| descriptor.id)
            .collect()
    }

    /// Find a parser by stable ID.
    #[must_use]
    pub fn find(&self, id: &str) -> Option<&dyn MetadataParser> {
        self.parsers
            .iter()
            .find(|parser| parser.descriptor().id == id)
            .map(Arc::as_ref)
    }

    /// Select a parser using positive content evidence only.
    ///
    /// Registration order never decides a tie. Extension and filename hints
    /// are reported but cannot override content evidence; a misnamed file is
    /// selected by its actual structure.
    #[must_use]
    pub fn select(&self, input: &ParserInput<'_>) -> Selection {
        let mut candidates = Vec::new();
        let mut rejected = Vec::new();
        for parser in &self.parsers {
            let descriptor = parser.descriptor();
            let detection = parser.detect(input);
            if detection.recognized {
                candidates.push(Candidate {
                    id: descriptor.id.to_owned(),
                    family: descriptor.family.to_owned(),
                    score: detection.score,
                    application: detection.application,
                    version: detection.version,
                    supported_version: detection.supported_version,
                    reason: detection.reason,
                });
            } else {
                rejected.push(descriptor.id.to_owned());
            }
        }
        candidates.sort_by(|left, right| {
            right
                .score
                .cmp(&left.score)
                .then_with(|| left.id.cmp(&right.id))
        });
        rejected.sort();
        let top_score = candidates.first().map(|candidate| candidate.score);
        let top: Vec<_> = candidates
            .iter()
            .filter(|candidate| Some(candidate.score) == top_score)
            .collect();
        if top.is_empty() {
            return Selection {
                selected: None,
                application: None,
                version: None,
                supported_version: true,
                ambiguous: false,
                forced: false,
                candidates,
                rejected,
                reason: "no parser matched positive content evidence".to_owned(),
            };
        }
        if top.len() > 1 {
            let ids = top
                .iter()
                .map(|candidate| candidate.id.clone())
                .collect::<Vec<_>>()
                .join(", ");
            let count = top.len();
            return Selection {
                selected: None,
                application: None,
                version: None,
                supported_version: true,
                ambiguous: true,
                forced: false,
                candidates,
                rejected,
                reason: format!("{count} parsers share the strongest evidence: {ids}"),
            };
        }
        let winner = top[0].clone();
        Selection {
            selected: Some(winner.id.clone()),
            application: winner.application.clone(),
            version: winner.version.clone(),
            supported_version: winner.supported_version,
            ambiguous: false,
            forced: false,
            candidates,
            rejected,
            reason: winner.reason,
        }
    }

    /// Force a registered parser for diagnosis while retaining normal selection
    /// in the result.
    ///
    /// # Errors
    /// Returns the unknown ID.
    pub fn force(&self, input: &ParserInput<'_>, id: &str) -> Result<Selection, String> {
        let normal = self.select(input);
        if self.find(id).is_none() {
            return Err(id.to_owned());
        }
        let mut forced = normal.clone();
        forced.forced = true;
        forced.ambiguous = false;
        forced.selected = Some(id.to_owned());
        forced.reason = format!(
            "forced by --parser; normal detection {}",
            normal.selected.as_deref().map_or_else(
                || "did not select a parser".to_owned(),
                |selected| { format!("selected {selected}") }
            )
        );
        if let Some(candidate) = normal
            .candidates
            .iter()
            .find(|candidate| candidate.id == id)
        {
            forced.application.clone_from(&candidate.application);
            forced.version.clone_from(&candidate.version);
            forced.supported_version = candidate.supported_version;
        }
        Ok(forced)
    }
}

/// Detection-only helper used by inventory tests.
#[must_use]
pub fn describe_detection(detection: &Detection) -> String {
    if detection.recognized {
        detection.reason.clone()
    } else {
        "not recognized".to_owned()
    }
}
