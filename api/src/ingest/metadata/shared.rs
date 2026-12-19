//! Adapter between API source discovery and the shared metadata engine.
//!
//! The adapter supplies already-decoded text from the existing bounded source
//! reader. Parsing and field resolution happen in `melodee-metadata`; this
//! module only converts the result back into the API's established source
//! structures.

/// Adapter-side source identity supplied with shared claims.
pub(crate) struct SharedSource {
    pub id: String,
    pub parser: String,
}

/// Parsed shared result and its resolved document.
pub(crate) struct SharedSidecar {
    pub parsed: melodee_metadata::ParsedSource,
    pub resolution: melodee_metadata::Resolution,
}

/// Parse one bounded already-decoded sidecar. `forced` is used only to select a
/// known syntax when the API caller has already classified the extension; it
/// does not grant metadata authority.
pub(crate) fn parse(input: &str, name: &str, forced: Option<&str>) -> Option<SharedSidecar> {
    let registry = melodee_metadata::Registry::production();
    let parsed = melodee_metadata::parse_bytes(
        &registry,
        name,
        input.as_bytes(),
        melodee_metadata::InputRole::Ordinary,
        &melodee_metadata::ParseContext::default(),
        forced,
    )
    .ok()?;
    let claims = parsed.claims.clone();
    let resolution = melodee_metadata::resolve(melodee_metadata::ResolutionInput {
        claims,
        sources: vec![melodee_metadata::SourceInfo {
            id: parsed.name.clone(),
            path: parsed.name.clone(),
            parser: parsed
                .parser_id
                .clone()
                .unwrap_or_else(|| "unknown".to_owned()),
            application: parsed.application.clone(),
            version: parsed.version.clone(),
        }],
        audio_files: Vec::new(),
    });
    Some(SharedSidecar { parsed, resolution })
}

/// Read the reserved operator file as trusted correction claims. The role is
/// supplied by the adapter after identifying the exact reserved filename; the
/// file content cannot assign itself this role.
pub(crate) fn operator_claims(input: &str, name: &str) -> Vec<melodee_metadata::Claim> {
    let registry = melodee_metadata::Registry::production();
    melodee_metadata::parse_bytes(
        &registry,
        name,
        input.as_bytes(),
        melodee_metadata::InputRole::Operator,
        &melodee_metadata::ParseContext::default(),
        Some("json"),
    )
    .map_or_else(|_| Vec::new(), |parsed| parsed.claims)
}
