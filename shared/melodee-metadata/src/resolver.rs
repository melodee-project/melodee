//! Deterministic field resolution with explicit precedence and retained
//! conflicts. This module never reads a file or resolves a catalog entity.

use std::collections::{BTreeMap, BTreeSet};

use crate::document::{
    AppliedCorrection, ConflictClaim, ConflictRecord, CreditRecord, DiscRecord, MetadataDocumentV2,
    ProvenanceEntry, ReleaseFields, SourceRecord, TrackRecord,
};
use crate::model::{
    Claim, Diagnostic, FieldKey, FieldKind, Location, Severity, SourceClass, TrackRef, Value,
};

/// Source metadata supplied by the adapter. Parser IDs are descriptive.
#[derive(Debug, Clone)]
pub struct SourceInfo {
    pub id: String,
    pub path: String,
    pub parser: String,
    pub application: Option<String>,
    pub version: Option<String>,
}

/// All evidence for one release-like scope. The adapter decides which sources
/// are included; containing bytes, parsers or classes cannot create operator
/// authority unintentionally.
#[derive(Debug, Clone, Default)]
pub struct ResolutionInput {
    pub claims: Vec<Claim>,
    pub sources: Vec<SourceInfo>,
    /// Safe relative paths of audio observations already verified by the
    /// adapter. Corrections may add fields to these tracks but cannot invent a
    /// file outside this set or create a cut.
    pub audio_files: Vec<String>,
}

/// Resolution result and diagnostics from applying corrections.
#[derive(Debug, Clone)]
pub struct Resolution {
    pub document: MetadataDocumentV2,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Default)]
struct Slot {
    disc: Option<u16>,
    number: Option<u16>,
    file: Option<String>,
    segment: Option<u16>,
    claims: Vec<Claim>,
}

/// Resolve supplied claims into a typed document.
#[must_use]
pub fn resolve(input: ResolutionInput) -> Resolution {
    let mut diagnostics = Vec::new();
    let mut sources: BTreeMap<String, SourceInfo> = input
        .sources
        .into_iter()
        .map(|source| (source.id.clone(), source))
        .collect();
    for claim in &input.claims {
        sources
            .entry(claim.source_id.clone())
            .or_insert_with(|| SourceInfo {
                id: claim.source_id.clone(),
                path: claim.source_id.clone(),
                parser: claim.source_id.clone(),
                application: None,
                version: None,
            });
    }

    let mut corrections = Vec::new();
    let mut ordinary = Vec::new();
    for claim in input.claims {
        if claim.source == SourceClass::Operator {
            corrections.push(claim);
        } else {
            ordinary.push(claim);
        }
    }
    let release_claims: Vec<Claim> = ordinary
        .iter()
        .filter(|claim| matches!(claim.key, FieldKey::Release(_) | FieldKey::Disc { .. }))
        .cloned()
        .collect();
    let known_audio: BTreeSet<String> = input.audio_files.into_iter().collect();
    let mut slots = bind_tracks(
        ordinary
            .into_iter()
            .filter(|claim| matches!(claim.key, FieldKey::Track { .. })),
        &known_audio,
        &mut diagnostics,
    );

    let mut release_corrections = Vec::new();
    let mut applied_corrections = Vec::new();
    for correction in corrections {
        match &correction.key {
            FieldKey::Release(_) | FieldKey::Disc { .. } => {
                applied_corrections.push(AppliedCorrection {
                    target: correction.key.key(),
                    value: correction.value.clone(),
                });
                release_corrections.push(correction);
            }
            FieldKey::Track { track, field } => {
                if matches!(
                    field,
                    FieldKind::TrackFile
                        | FieldKind::TrackNumber
                        | FieldKind::TrackDisc
                        | FieldKind::TrackSegment
                ) {
                    diagnostics.push(Diagnostic::new(
                        "INVALID_OVERRIDE_TARGET",
                        Severity::Error,
                        "a correction cannot change track identity, position, disc or file",
                    ));
                    continue;
                }
                match bind_correction(&mut slots, track, &known_audio) {
                    Some(index) => {
                        applied_corrections.push(AppliedCorrection {
                            target: correction.key.key(),
                            value: correction.value.clone(),
                        });
                        slots[index].claims.push(correction);
                    }
                    None => diagnostics.push(Diagnostic::new(
                        "INVALID_OVERRIDE_TARGET",
                        Severity::Error,
                        format!(
                            "correction target {} does not identify exactly one track",
                            track.key()
                        ),
                    )),
                }
            }
        }
    }

    let mut all_release_claims = release_claims;
    all_release_claims.extend(release_corrections);
    let (release, release_provenance, conflicts) = resolve_release(&all_release_claims, &sources);

    let mut tracks = Vec::new();
    let mut provenance = release_provenance;
    let mut conflicts = conflicts;
    let mut credits = Vec::new();
    let mut discs: Vec<DiscRecord> = Vec::new();
    let disc_titles = resolve_disc_titles(
        &all_release_claims,
        &sources,
        &mut provenance,
        &mut conflicts,
    );

    for slot in slots {
        let file = slot.file.clone();
        let segment = slot.segment;
        let default_disc = slot.disc;
        let default_number = slot.number;
        let reference = TrackRef {
            disc: default_disc,
            number: default_number,
            file: file.clone(),
            segment,
        };
        let mut track = TrackRecord {
            disc: default_disc,
            number: default_number,
            file: file.clone(),
            segment,
            ..TrackRecord::default()
        };
        let mut track_provenance = BTreeMap::new();
        let mut track_conflicts = Vec::new();
        let explicit_number = field_claims(&slot.claims, FieldKind::TrackNumber);
        let explicit_disc = field_claims(&slot.claims, FieldKind::TrackDisc);
        if let Some(value) = resolve_simple(
            FieldKind::TrackNumber,
            &explicit_number,
            &mut track_provenance,
            &mut track_conflicts,
            &sources,
        ) {
            if let Value::Number(number) = value {
                track.number = u16::try_from(number).ok();
            }
        }
        if let Some(value) = resolve_simple(
            FieldKind::TrackDisc,
            &explicit_disc,
            &mut track_provenance,
            &mut track_conflicts,
            &sources,
        ) {
            if let Value::Number(disc) = value {
                track.disc = u16::try_from(disc).ok();
            }
        }
        if let Some(value) = resolve_simple(
            FieldKind::TrackTitle,
            &field_claims(&slot.claims, FieldKind::TrackTitle),
            &mut track_provenance,
            &mut track_conflicts,
            &sources,
        ) {
            track.title = value.as_text().map(ToOwned::to_owned);
        }
        if let Some(value) = resolve_simple(
            FieldKind::TrackArtist,
            &field_claims(&slot.claims, FieldKind::TrackArtist),
            &mut track_provenance,
            &mut track_conflicts,
            &sources,
        ) {
            track.artist = value.as_text().map(ToOwned::to_owned);
        }
        if let Some(value) = resolve_simple(
            FieldKind::TrackPerformer,
            &field_claims(&slot.claims, FieldKind::TrackPerformer),
            &mut track_provenance,
            &mut track_conflicts,
            &sources,
        ) {
            track.performer = value.as_text().map(ToOwned::to_owned);
        }
        if let Some(value) = resolve_simple(
            FieldKind::PlaylistOrder,
            &field_claims(&slot.claims, FieldKind::PlaylistOrder),
            &mut track_provenance,
            &mut track_conflicts,
            &sources,
        ) {
            if let Value::Number(order) = value {
                track.order = Some(order);
            }
        }
        for claim in field_claims(&slot.claims, FieldKind::Credit) {
            if let Value::Text(name) = &claim.value {
                track.credits.push(CreditRecord {
                    role: "credit".to_owned(),
                    name: name.clone(),
                    track: Some(reference.key()),
                });
            }
        }
        if let Some(disc) = track.disc {
            if let Some(title) = disc_titles.get(&disc) {
                if !discs.iter().any(|record| record.disc == disc) {
                    discs.push(DiscRecord {
                        disc,
                        title: Some(title.clone()),
                    });
                }
            } else if !discs.iter().any(|record| record.disc == disc) {
                discs.push(DiscRecord { disc, title: None });
            }
        }
        let prefix = format!("track[{}].", reference.key());
        for (key, entry) in track_provenance {
            provenance.insert(
                format!("{prefix}{}", key.strip_prefix("track.").unwrap_or(&key)),
                entry,
            );
        }
        for conflict in &mut track_conflicts {
            conflict.target = reference.key();
        }
        conflicts.extend(track_conflicts);
        tracks.push(track);
    }
    discs.sort_by_key(|record| record.disc);
    tracks.sort_by(|left, right| {
        left.disc
            .cmp(&right.disc)
            .then(left.number.cmp(&right.number))
            .then(left.file.cmp(&right.file))
            .then(left.segment.cmp(&right.segment))
    });

    // Release credits are carried without manufacturing artists from combined
    // billing strings. No parser currently emits them, but the model supports
    // adapters supplying explicit credit claims.
    for claim in field_claims(&all_release_claims, FieldKind::Credit) {
        if let Value::Text(name) = &claim.value {
            credits.push(CreditRecord {
                role: "credit".to_owned(),
                name: name.clone(),
                track: None,
            });
        }
    }

    let mut sources: Vec<SourceRecord> = sources
        .into_values()
        .map(|source| SourceRecord {
            id: source.id,
            path: source.path,
            parser: source.parser,
            application: source.application,
            version: source.version,
        })
        .collect();
    sources.sort_by(|left, right| left.id.cmp(&right.id));
    conflicts.sort_by(|left, right| {
        left.target
            .cmp(&right.target)
            .then(left.field.cmp(&right.field))
            .then(left.resolution.cmp(&right.resolution))
    });
    provenance.retain(|_, entry| !entry.source.starts_with('/') && !entry.source.contains(":\\"));

    Resolution {
        document: MetadataDocumentV2 {
            schema_version: crate::document::SCHEMA_VERSION,
            generated_by: Some("melodee".to_owned()),
            release,
            discs,
            tracks,
            credits,
            conflicts,
            sources,
            provenance,
            overrides: BTreeMap::new(),
            applied_corrections,
            extensions: BTreeMap::new(),
        },
        diagnostics,
    }
}

fn bind_tracks(
    claims: impl Iterator<Item = Claim>,
    known_audio: &BTreeSet<String>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<Slot> {
    let claims: Vec<Claim> = claims.collect();
    let mut file_slots: Vec<Slot> = Vec::new();
    let mut number_claims = Vec::new();
    for claim in claims {
        let FieldKey::Track { track, .. } = &claim.key else {
            continue;
        };
        let resolved_file = track.file.as_ref().map(|file| {
            if known_audio.is_empty() || known_audio.contains(file) {
                return file.clone();
            }
            resolve_known_audio_by_stem(file, known_audio).unwrap_or_else(|| file.clone())
        });
        if let Some(file) = resolved_file {
            if let Some(slot) = file_slots.iter_mut().find(|slot| {
                slot.file.as_deref() == Some(file.as_str())
                    && slot.segment == track.segment
                    && compatible_disc(slot.disc, track.disc)
            }) {
                if slot.disc.is_none() {
                    slot.disc = track.disc;
                }
                if slot.number.is_none() {
                    slot.number = track.number;
                }
                slot.claims.push(claim);
            } else {
                file_slots.push(Slot {
                    disc: track.disc,
                    number: track.number,
                    file: Some(file.clone()),
                    segment: track.segment,
                    claims: vec![claim],
                });
            }
        } else {
            number_claims.push(claim);
        }
    }
    for claim in number_claims {
        let FieldKey::Track { track, .. } = &claim.key else {
            continue;
        };
        let matching: Vec<usize> = file_slots
            .iter()
            .enumerate()
            .filter(|(_, slot)| {
                compatible_disc(slot.disc, track.disc) && slot.number == track.number
            })
            .map(|(index, _)| index)
            .collect();
        match matching.as_slice() {
            [only] => file_slots[*only].claims.push(claim),
            [] => {
                if let Some(slot) = file_slots.iter_mut().find(|slot| {
                    compatible_disc(slot.disc, track.disc)
                        && slot.number == track.number
                        && slot.file.is_none()
                }) {
                    slot.claims.push(claim);
                } else {
                    file_slots.push(Slot {
                        disc: track.disc,
                        number: track.number,
                        file: None,
                        segment: track.segment,
                        claims: vec![claim],
                    });
                }
            }
            _ => diagnostics.push(Diagnostic::new(
                "TRACK_BINDING_AMBIGUOUS",
                Severity::Warning,
                format!(
                    "position {} matches more than one file; its evidence was not assigned to an arbitrary track",
                    track.key()
                ),
            )),
        }
    }
    file_slots
}

fn resolve_known_audio_by_stem(reference: &str, known_audio: &BTreeSet<String>) -> Option<String> {
    let ref_name = reference.rsplit('/').next().unwrap_or(reference);
    if let Some(exact) = known_audio
        .iter()
        .find(|candidate| candidate.eq_ignore_ascii_case(reference))
    {
        return Some(exact.clone());
    }
    let ref_stem = std::path::Path::new(ref_name)
        .file_stem()
        .and_then(|s| s.to_str())?;
    let mut matches = known_audio.iter().filter(|candidate| {
        let cand_name = candidate.rsplit('/').next().unwrap_or(candidate);
        std::path::Path::new(cand_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|stem| stem.eq_ignore_ascii_case(ref_stem))
    });
    let first = matches.next()?;
    if matches.next().is_none() {
        Some(first.clone())
    } else {
        None
    }
}

fn compatible_disc(left: Option<u16>, right: Option<u16>) -> bool {
    left.is_none() || right.is_none() || left == right
}

fn bind_correction(
    slots: &mut Vec<Slot>,
    reference: &TrackRef,
    known_audio: &BTreeSet<String>,
) -> Option<usize> {
    if let Some(file) = &reference.file {
        if let Some(index) = slots.iter().position(|slot| {
            slot.file.as_deref() == Some(file.as_str())
                && (reference.segment.is_none() || slot.segment == reference.segment)
        }) {
            return Some(index);
        }
        if known_audio.contains(file) {
            slots.push(Slot {
                disc: reference.disc,
                number: reference.number,
                file: Some(file.clone()),
                segment: reference.segment,
                claims: Vec::new(),
            });
            return Some(slots.len() - 1);
        }
        return None;
    }
    let matches: Vec<usize> = slots
        .iter()
        .enumerate()
        .filter(|(_, slot)| {
            slot.number == reference.number
                && compatible_disc(slot.disc, reference.disc)
                && reference
                    .disc
                    .is_none_or(|disc| slot.disc.is_none_or(|value| value == disc))
        })
        .map(|(index, _)| index)
        .collect();
    (matches.len() == 1).then_some(matches[0])
}

fn field_claims(claims: &[Claim], kind: FieldKind) -> Vec<Claim> {
    claims
        .iter()
        .filter(|claim| claim.key.kind() == kind)
        .cloned()
        .collect()
}

fn resolve_release(
    claims: &[Claim],
    sources: &BTreeMap<String, SourceInfo>,
) -> (
    ReleaseFields,
    BTreeMap<String, ProvenanceEntry>,
    Vec<ConflictRecord>,
) {
    let mut release = ReleaseFields::default();
    let mut provenance = BTreeMap::new();
    let mut conflicts = Vec::new();
    for (kind, slot) in [
        (FieldKind::ReleaseTitle, &mut release.title),
        (FieldKind::ReleaseArtist, &mut release.artist),
        (FieldKind::Genre, &mut release.genre),
        (FieldKind::ReleaseType, &mut release.release_type),
        (FieldKind::ReleaseDate, &mut release.date),
    ] {
        let value = resolve_simple(
            kind,
            &field_claims(claims, kind),
            &mut provenance,
            &mut conflicts,
            sources,
        );
        if let Some(Value::Text(text)) = value {
            *slot = Some(text);
        }
    }
    for (kind, slot) in [
        (FieldKind::ReleaseYear, &mut release.year),
        (FieldKind::OriginalYear, &mut release.original_year),
        (FieldKind::ReissueYear, &mut release.reissue_year),
    ] {
        let value = resolve_simple(
            kind,
            &field_claims(claims, kind),
            &mut provenance,
            &mut conflicts,
            sources,
        );
        if let Some(Value::Year(year)) = value {
            *slot = Some(year);
        }
    }
    (release, provenance, conflicts)
}

fn resolve_simple(
    kind: FieldKind,
    claims: &[Claim],
    provenance: &mut BTreeMap<String, ProvenanceEntry>,
    conflicts: &mut Vec<ConflictRecord>,
    sources: &BTreeMap<String, SourceInfo>,
) -> Option<Value> {
    if claims.is_empty() {
        return None;
    }
    let mut ordered = claims.to_vec();
    ordered.sort_by(|left, right| {
        rank(kind, right)
            .cmp(&rank(kind, left))
            .then_with(|| left.source_id.cmp(&right.source_id))
            .then_with(|| location_key(&left.location).cmp(&location_key(&right.location)))
            .then_with(|| left.value.display().cmp(&right.value.display()))
    });
    let winner = ordered[0].clone();
    let field_key = match &winner.key {
        FieldKey::Release(field) => format!("release.{}", field.path_name()),
        FieldKey::Disc { disc, field } => format!("disc[{disc}].{}", field.path_name()),
        FieldKey::Track { field, .. } => format!("track.{}", field.path_name()),
    };
    let source = sources.get(&winner.source_id);
    provenance.insert(
        field_key,
        ProvenanceEntry {
            source: winner.source_id.clone(),
            parser: source.map_or_else(|| winner.source_id.clone(), |source| source.parser.clone()),
            line: match &winner.location {
                Location::Line { line } => Some(*line),
                _ => None,
            },
            pointer: match &winner.location {
                Location::Pointer { pointer } => Some(pointer.clone()),
                _ => None,
            },
            confidence: winner.confidence,
            original: winner.original.clone(),
        },
    );

    let values: Vec<&Claim> = ordered
        .iter()
        .filter(|claim| claim.value.equivalent(&winner.value, kind.semantics()))
        .collect();
    let differing: Vec<&Claim> = ordered
        .iter()
        .filter(|claim| !claim.value.equivalent(&winner.value, kind.semantics()))
        .collect();
    let operator_values: Vec<&Claim> = ordered
        .iter()
        .filter(|claim| claim.source == SourceClass::Operator)
        .collect();
    let strong_differing = differing.iter().any(|claim| is_strong(kind, claim.source));
    let operator_conflict = operator_values.len() > 1
        && operator_values
            .iter()
            .any(|claim| !claim.value.equivalent(&winner.value, kind.semantics()));
    if (strong_differing && !operator_values.is_empty())
        || operator_conflict
        || (strong_differing && !differing.is_empty())
    {
        let resolution = if operator_values.is_empty() || operator_conflict {
            "unresolved"
        } else {
            "explicit_correction"
        };
        let mut competing: Vec<&Claim> = values;
        competing.extend(differing.iter().copied());
        if !competing
            .iter()
            .any(|claim| !claim.value.equivalent(&winner.value, kind.semantics()))
        {
            return Some(winner.value);
        }
        conflicts.push(ConflictRecord {
            target: target_label(&winner.key),
            field: kind.path_name().to_owned(),
            resolution: resolution.to_owned(),
            chosen: Some(winner.value.clone()),
            claims: competing
                .into_iter()
                .map(|claim| ConflictClaim {
                    value: claim.value.clone(),
                    source: claim.source_id.clone(),
                    parser: sources
                        .get(&claim.source_id)
                        .map_or_else(|| claim.source_id.clone(), |source| source.parser.clone()),
                    source_class: claim.source,
                    location: Some(claim.location.clone()),
                    confidence: claim.confidence,
                    selected: claim.source_id == winner.source_id
                        && claim.value.equivalent(&winner.value, kind.semantics()),
                })
                .collect(),
        });
    }
    Some(winner.value)
}

fn resolve_disc_titles(
    claims: &[Claim],
    sources: &BTreeMap<String, SourceInfo>,
    provenance: &mut BTreeMap<String, ProvenanceEntry>,
    conflicts: &mut Vec<ConflictRecord>,
) -> BTreeMap<u16, String> {
    let mut titles = BTreeMap::new();
    let discs: BTreeSet<u16> = claims
        .iter()
        .filter_map(|claim| match claim.key {
            FieldKey::Disc { disc, .. } => Some(disc),
            _ => None,
        })
        .collect();
    for disc in discs {
        let filtered: Vec<Claim> = claims
            .iter()
            .filter(
                |claim| matches!(claim.key, FieldKey::Disc { disc: value, .. } if value == disc),
            )
            .cloned()
            .collect();
        if let Some(value) = resolve_simple(
            FieldKind::DiscTitle,
            &filtered,
            provenance,
            conflicts,
            sources,
        ) && let Some(text) = value.as_text()
        {
            titles.insert(disc, text.to_owned());
        }
    }
    titles
}

fn target_label(key: &FieldKey) -> String {
    match key {
        FieldKey::Release(_) => "release".to_owned(),
        FieldKey::Disc { disc, .. } => format!("disc[{disc}]"),
        FieldKey::Track { track, .. } => track.key(),
    }
}

fn location_key(location: &Location) -> String {
    match location {
        Location::Line { line } => format!("line:{line:010}"),
        Location::Pointer { pointer } => format!("pointer:{pointer}"),
        Location::File => "file".to_owned(),
    }
}

#[allow(clippy::match_wildcard_for_single_variants)]
fn rank(kind: FieldKind, claim: &Claim) -> u16 {
    let base = match kind {
        FieldKind::ReleaseTitle | FieldKind::ReleaseArtist => match claim.source {
            SourceClass::Operator => 1_000,
            SourceClass::Cue => 900,
            SourceClass::Json => 800,
            SourceClass::Nfo => 700,
            SourceClass::EmbeddedTag => 600,
            SourceClass::Playlist => 450,
            SourceClass::RipLog => 400,
            SourceClass::QualityText => 200,
            SourceClass::Filename => 50,
            SourceClass::Directory => 150,
            SourceClass::Ancestor => 100,
            _ => 0,
        },
        FieldKind::ReleaseYear => match claim.source {
            SourceClass::Operator => 1_000,
            SourceClass::Cue => 900,
            SourceClass::Json => 800,
            SourceClass::Nfo => 700,
            SourceClass::EmbeddedTag => 600,
            SourceClass::Playlist => 450,
            SourceClass::Filename => 0,
            SourceClass::RipLog | SourceClass::QualityText | SourceClass::Inventory => 0,
            SourceClass::Directory => 150,
            SourceClass::Ancestor => 100,
        },
        FieldKind::TrackTitle => match claim.source {
            SourceClass::Operator => 1_000,
            SourceClass::Cue => 900,
            SourceClass::Json => 800,
            SourceClass::Nfo => 750,
            SourceClass::EmbeddedTag => 700,
            SourceClass::Playlist => 600,
            SourceClass::RipLog => 500,
            SourceClass::QualityText => 400,
            SourceClass::Filename => 150,
            _ => 0,
        },
        FieldKind::TrackArtist | FieldKind::TrackPerformer => match claim.source {
            SourceClass::Operator => 1_000,
            SourceClass::Cue => 900,
            SourceClass::Json => 800,
            SourceClass::EmbeddedTag => 750,
            SourceClass::Playlist => 650,
            SourceClass::RipLog => 500,
            _ => 0,
        },
        FieldKind::TrackNumber | FieldKind::TrackDisc => match claim.source {
            SourceClass::Operator => 1_000,
            SourceClass::Cue => 900,
            SourceClass::Json => 850,
            SourceClass::Playlist => 800,
            SourceClass::EmbeddedTag => 750,
            SourceClass::RipLog => 500,
            SourceClass::Filename => 100,
            _ => 0,
        },
        FieldKind::TrackFile | FieldKind::TrackSegment => match claim.source {
            SourceClass::Cue => 900,
            SourceClass::EmbeddedTag => 700,
            SourceClass::Playlist => 650,
            _ => 0,
        },
        FieldKind::PlaylistOrder => match claim.source {
            SourceClass::Operator => 1_000,
            SourceClass::Playlist => 800,
            _ => 200,
        },
        FieldKind::Credit => match claim.source {
            SourceClass::Operator => 1_000,
            SourceClass::EmbeddedTag => 700,
            SourceClass::Json => 650,
            _ => 300,
        },
        _ => match claim.source {
            SourceClass::Operator => 1_000,
            SourceClass::Cue => 900,
            SourceClass::Json => 800,
            SourceClass::Nfo => 700,
            SourceClass::EmbeddedTag => 600,
            SourceClass::Playlist => 450,
            SourceClass::RipLog => 400,
            SourceClass::QualityText => 200,
            SourceClass::Directory => 150,
            SourceClass::Ancestor => 100,
            _ => 0,
        },
    };
    base + u16::from(claim.field_rank).min(90)
}

fn is_strong(_kind: FieldKind, class: SourceClass) -> bool {
    if class == SourceClass::Operator {
        return true;
    }
    matches!(
        class,
        SourceClass::Cue | SourceClass::Json | SourceClass::Nfo | SourceClass::EmbeddedTag
    )
}
