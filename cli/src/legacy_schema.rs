//! C2B: schema-1 legacy export verification and non-mutating preparation.
//!
//! The field sets below are taken from the authoritative schema-1 export, not
//! from aggregate counts: the manifest keys, the twelve declared members and the
//! row shapes of `users`, `groups`, `catalog-evidence`, `entity-states` and
//! `track-plays` were observed in a real package whose SHA-256 matches the
//! upstream reference evidence. The seven members that are empty in that package
//! have no observed row schema; a non-empty one fails closed instead of being
//! guessed. See `design/evidence/LEGACY-SCHEMA-1.md`.

use crate::{
    error::{CliError, Result},
    legacy_package::{DATA_MEMBERS, LINE_LIMIT, MANIFEST, Package, ROW_LIMIT},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::Path,
};

const PROBLEM_LIMIT: usize = 50;

#[derive(Debug, Clone, serde::Serialize)]
struct Problem {
    code: &'static str,
    member: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    row: Option<u64>,
}

#[derive(Default)]
struct Problems {
    total: u64,
    schema_total: u64,
    items: Vec<Problem>,
}

impl Problems {
    fn push(&mut self, code: &'static str, member: &'static str, row: Option<u64>) {
        self.total += 1;
        if self.items.len() < PROBLEM_LIMIT {
            self.items.push(Problem { code, member, row });
        }
    }

    fn push_schema(&mut self, code: &'static str, member: &'static str, row: Option<u64>) {
        self.schema_total += 1;
        self.push(code, member, row);
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    schema_version: u32,
    generated_at: String,
    generator: Generator,
    source: Source,
    reference_only: ReferenceOnly,
    checksums: BTreeMap<String, String>,
    counts: BTreeMap<String, u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Generator {
    name: String,
    version: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    facts: String,
    fingerprint: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReferenceOnly {
    #[serde(rename = "PlayQues")]
    play_ques: ReferenceCount,
    #[serde(rename = "absentTables")]
    absent_tables: ReferenceCount,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReferenceCount {
    count: u64,
    reason: String,
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year.is_multiple_of(400) || (year.is_multiple_of(4) && !year.is_multiple_of(100)) => {
            29
        }
        2 => 28,
        _ => 0,
    }
}

fn digits(bytes: &[u8]) -> bool {
    bytes.iter().all(u8::is_ascii_digit)
}

fn parse(bytes: &[u8]) -> Option<u32> {
    std::str::from_utf8(bytes).ok()?.parse().ok()
}

fn valid_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    if !(digits(&bytes[0..4]) && digits(&bytes[5..7]) && digits(&bytes[8..10])) {
        return false;
    }
    let (Some(year), Some(month), Some(day)) = (
        parse(&bytes[0..4]),
        parse(&bytes[5..7]),
        parse(&bytes[8..10]),
    ) else {
        return false;
    };
    year > 0 && (1..=12).contains(&month) && day > 0 && day <= days_in_month(year, month)
}

/// UTC RFC 3339 timestamp with optional fractional seconds and a mandatory `Z`.
fn valid_timestamp(value: &str) -> bool {
    let bytes = value.as_bytes();
    if !value.is_ascii() || bytes.len() < 20 {
        return false;
    }
    if bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return false;
    }
    if !(digits(&bytes[0..4])
        && digits(&bytes[5..7])
        && digits(&bytes[8..10])
        && digits(&bytes[11..13])
        && digits(&bytes[14..16])
        && digits(&bytes[17..19]))
    {
        return false;
    }
    let (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second)) = (
        parse(&bytes[0..4]),
        parse(&bytes[5..7]),
        parse(&bytes[8..10]),
        parse(&bytes[11..13]),
        parse(&bytes[14..16]),
        parse(&bytes[17..19]),
    ) else {
        return false;
    };
    if year == 0
        || !(1..=12).contains(&month)
        || day == 0
        || day > days_in_month(year, month)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return false;
    }
    let rest = &value[19..];
    let rest = if let Some(fraction) = rest.strip_prefix('.') {
        let count = fraction.bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=9).contains(&count) {
            return false;
        }
        &fraction[count..]
    } else {
        rest
    };
    rest == "Z"
}

fn sha256_hex(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn bounded_text(value: &str, max: usize) -> bool {
    !value.is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}

fn bounded_optional(value: Option<&str>, max: usize) -> bool {
    value.is_none_or(|value| value.len() <= max && !value.chars().any(char::is_control))
}

fn identifier(value: &str) -> bool {
    !value.is_empty() && value.len() <= 512 && !value.chars().any(char::is_control)
}

impl Manifest {
    fn validate(&self) -> Result<()> {
        if self.schema_version != 1 {
            return Err(CliError::input(
                "unsupported legacy manifest schema version",
            ));
        }
        if !valid_timestamp(&self.generated_at) {
            return Err(CliError::input(
                "legacy manifest generatedAt is not a UTC timestamp",
            ));
        }
        if !bounded_text(&self.generator.name, 256) || !bounded_text(&self.generator.version, 256) {
            return Err(CliError::input("legacy manifest generator is invalid"));
        }
        if !bounded_text(&self.source.facts, 512) || !bounded_text(&self.source.fingerprint, 512) {
            return Err(CliError::input("legacy manifest source is invalid"));
        }
        if !bounded_text(&self.reference_only.play_ques.reason, 1024)
            || !bounded_text(&self.reference_only.absent_tables.reason, 1024)
        {
            return Err(CliError::input(
                "legacy manifest referenceOnly reasons are invalid",
            ));
        }
        if self.checksums.len() != DATA_MEMBERS.len()
            || self.counts.len() != DATA_MEMBERS.len()
            || !DATA_MEMBERS.iter().all(|member| {
                self.checksums.contains_key(*member) && self.counts.contains_key(*member)
            })
        {
            return Err(CliError::input(
                "legacy manifest does not cover exactly the supported members",
            ));
        }
        if !self.checksums.values().all(|checksum| sha256_hex(checksum)) {
            return Err(CliError::input(
                "legacy manifest checksums must be SHA-256 hex values",
            ));
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ArtistEvidence {
    kind: String,
    public_id: String,
    artist: String,
    artist_mbid: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReleaseEvidence {
    kind: String,
    public_id: String,
    artist: String,
    artist_mbid: Option<String>,
    release: String,
    release_date: String,
    release_mbid: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TrackEvidence {
    kind: String,
    public_id: String,
    artist: String,
    artist_mbid: Option<String>,
    title: String,
    release: String,
    release_date: String,
    release_mbid: Option<String>,
    track_mbid: Option<String>,
    track_number: i64,
    duration_ms: i64,
    file_size: i64,
    legacy_file_hash: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StateRow {
    created_at: String,
    updated_at: String,
    entity: String,
    entity_public_id: String,
    user_public_id: String,
    starred: bool,
    hated: bool,
    pinned: bool,
    rating: i64,
    play_count: i64,
    last_played_at: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PlayRow {
    played_at: String,
    track_public_id: String,
    user_public_id: String,
    duration_seconds: Option<i64>,
    completed: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UserRow {
    public_id: String,
    username: String,
    email: String,
    credential: Credential,
    is_admin: bool,
    is_editor: bool,
    enabled: bool,
    locked: bool,
    blacklisted: bool,
    created_at: String,
    updated_at: String,
    description: Option<String>,
    preferred_language: Option<String>,
    preferred_theme: Option<String>,
    time_zone_id: String,
}

/// Credential material is parsed only to validate shape. It is never rendered,
/// logged or imported; the struct intentionally has no `Debug` implementation.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Credential {
    algorithm: String,
    hash: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GroupRow {
    public_id: String,
    name: String,
    created_at: String,
    updated_at: String,
}

fn fingerprint(parts: &[&str]) -> String {
    let mut out = String::new();
    for part in parts {
        out.push_str(&part.len().to_string());
        out.push(':');
        out.push_str(part);
    }
    out
}

fn count_rows(name: &'static str, data: &[u8], problems: &mut Problems) -> u64 {
    let mut count = 0u64;
    for line in data.split(|byte| *byte == b'\n') {
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        count += 1;
        if line.len() > LINE_LIMIT {
            problems.push_schema("row_too_large", name, Some(count));
        }
        if count > ROW_LIMIT as u64 {
            problems.push_schema("row_limit", name, Some(count));
            break;
        }
    }
    count
}

fn iter_rows(
    name: &'static str,
    data: &[u8],
    problems: &mut Problems,
    mut visit: impl FnMut(u64, Value, &mut Problems),
) -> u64 {
    let mut count = 0u64;
    for line in data.split(|byte| *byte == b'\n') {
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        count += 1;
        if line.len() > LINE_LIMIT {
            problems.push_schema("row_too_large", name, Some(count));
            continue;
        }
        if count > ROW_LIMIT as u64 {
            problems.push_schema("row_limit", name, Some(count));
            break;
        }
        let value: Value = match serde_json::from_slice(line) {
            Ok(value) => value,
            Err(_) => {
                problems.push_schema("invalid_json", name, Some(count));
                continue;
            }
        };
        if !value.is_object() {
            problems.push_schema("row_not_object", name, Some(count));
            continue;
        }
        visit(count, value, problems);
    }
    count
}

fn schema_problem(problems: &mut Problems, code: &'static str, member: &'static str, row: u64) {
    problems.push_schema(code, member, Some(row));
}

#[derive(Default)]
struct Counters {
    artists: u64,
    releases: u64,
    tracks: u64,
    states: u64,
    states_without_evidence: u64,
    states_wrong_kind: u64,
    states_unknown_user: u64,
    duplicate_state_keys: u64,
    plays: u64,
    plays_completed: u64,
    plays_without_evidence: u64,
    plays_unknown_user: u64,
    positive_starred: u64,
    positive_hated: u64,
    pinned: u64,
    positive_ratings: u64,
    duplicate_evidence_ids: u64,
    contradictions: u64,
    tracks_with_track_mbid: u64,
    tracks_with_release_mbid: u64,
    tracks_with_artist_mbid: u64,
    tracks_without_provider_id: u64,
    users: u64,
    users_with_privileged_flags: u64,
    groups: u64,
    repeated_identity_candidates: u64,
    unsupported_members: Vec<&'static str>,
}

struct EvidenceMeta {
    kind: &'static str,
    fingerprint: String,
}

struct EvidenceState<'a> {
    seen: &'a mut HashMap<String, EvidenceMeta>,
    counters: &'a mut Counters,
    evidence_ok: &'a mut bool,
    problems: &'a mut Problems,
}

impl EvidenceState<'_> {
    fn record(&mut self, row: u64, public_id: String, kind: &'static str, fingerprint: String) {
        const MEMBER: &str = "catalog-evidence.ndjson";
        match self.seen.get(&public_id) {
            Some(existing) => {
                self.counters.duplicate_evidence_ids += 1;
                *self.evidence_ok = false;
                self.problems
                    .push("duplicate_evidence_public_id", MEMBER, Some(row));
                if existing.kind != kind || existing.fingerprint != fingerprint {
                    self.counters.contradictions += 1;
                    self.problems
                        .push("contradictory_identity_evidence", MEMBER, Some(row));
                }
            }
            None => {
                self.seen
                    .insert(public_id, EvidenceMeta { kind, fingerprint });
            }
        }
    }

    fn schema(&mut self, code: &'static str, row: u64) {
        self.problems
            .push_schema(code, "catalog-evidence.ndjson", Some(row));
    }
}

fn evidence_row(
    state: &mut EvidenceState<'_>,
    row: u64,
    value: Value,
    candidate_groups: &mut HashMap<String, u64>,
) {
    let kind = value.get("kind").and_then(Value::as_str).unwrap_or("");
    match kind {
        "artist" => match serde_json::from_value::<ArtistEvidence>(value) {
            Ok(record) if record.kind == "artist" => {
                if !identifier(&record.public_id)
                    || !bounded_optional(record.artist_mbid.as_deref(), 512)
                {
                    state.schema("invalid_identifier", row);
                    return;
                }
                state.counters.artists += 1;
                state.record(
                    row,
                    record.public_id,
                    "artist",
                    fingerprint(&[
                        "artist",
                        &record.artist,
                        record.artist_mbid.as_deref().unwrap_or(""),
                    ]),
                );
            }
            _ => state.schema("schema_invalid", row),
        },
        "release" => match serde_json::from_value::<ReleaseEvidence>(value) {
            Ok(record) if record.kind == "release" => {
                if !identifier(&record.public_id)
                    || !bounded_optional(record.artist_mbid.as_deref(), 512)
                    || !bounded_optional(record.release_mbid.as_deref(), 512)
                {
                    state.schema("invalid_identifier", row);
                    return;
                }
                if !valid_date(&record.release_date) {
                    state.schema("invalid_date", row);
                }
                state.counters.releases += 1;
                state.record(
                    row,
                    record.public_id,
                    "release",
                    fingerprint(&[
                        "release",
                        &record.artist,
                        record.artist_mbid.as_deref().unwrap_or(""),
                        &record.release,
                        &record.release_date,
                        record.release_mbid.as_deref().unwrap_or(""),
                    ]),
                );
            }
            _ => state.schema("schema_invalid", row),
        },
        "track" => match serde_json::from_value::<TrackEvidence>(value) {
            Ok(record) if record.kind == "track" => {
                if !identifier(&record.public_id)
                    || !bounded_optional(record.artist_mbid.as_deref(), 512)
                    || !bounded_optional(record.release_mbid.as_deref(), 512)
                    || !bounded_optional(record.track_mbid.as_deref(), 512)
                {
                    state.schema("invalid_identifier", row);
                    return;
                }
                if !valid_date(&record.release_date) {
                    state.schema("invalid_date", row);
                }
                if record.track_number < 0
                    || record.duration_ms < 0
                    || record.file_size < 0
                    || record.legacy_file_hash.is_empty()
                    || record.legacy_file_hash.len() > 4096
                {
                    state.schema("schema_invalid", row);
                }
                state.counters.tracks += 1;
                let track_mbid = record
                    .track_mbid
                    .as_deref()
                    .filter(|value| !value.is_empty());
                let release_mbid = record
                    .release_mbid
                    .as_deref()
                    .filter(|value| !value.is_empty());
                let artist_mbid = record
                    .artist_mbid
                    .as_deref()
                    .filter(|value| !value.is_empty());
                if track_mbid.is_some() {
                    state.counters.tracks_with_track_mbid += 1;
                }
                if release_mbid.is_some() {
                    state.counters.tracks_with_release_mbid += 1;
                }
                if artist_mbid.is_some() {
                    state.counters.tracks_with_artist_mbid += 1;
                }
                if track_mbid.is_none() && release_mbid.is_none() && artist_mbid.is_none() {
                    state.counters.tracks_without_provider_id += 1;
                }
                let candidate = fingerprint(&[&record.artist, &record.title, &record.release]);
                *candidate_groups.entry(candidate).or_insert(0) += 1;
                state.record(
                    row,
                    record.public_id,
                    "track",
                    fingerprint(&[
                        "track",
                        &record.artist,
                        record.artist_mbid.as_deref().unwrap_or(""),
                        &record.title,
                        &record.release,
                        &record.release_date,
                        record.release_mbid.as_deref().unwrap_or(""),
                        record.track_mbid.as_deref().unwrap_or(""),
                    ]),
                );
            }
            _ => state.schema("schema_invalid", row),
        },
        _ => state.schema("schema_invalid", row),
    }
}

fn evidence(
    data: &[u8],
    state: &mut EvidenceState<'_>,
    candidate_groups: &mut HashMap<String, u64>,
) -> u64 {
    const MEMBER: &str = "catalog-evidence.ndjson";
    let mut count = 0u64;
    for line in data.split(|byte| *byte == b'\n') {
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        count += 1;
        if line.len() > LINE_LIMIT {
            state
                .problems
                .push_schema("row_too_large", MEMBER, Some(count));
            continue;
        }
        if count > ROW_LIMIT as u64 {
            state.problems.push_schema("row_limit", MEMBER, Some(count));
            break;
        }
        let value: Value = match serde_json::from_slice(line) {
            Ok(value) => value,
            Err(_) => {
                state
                    .problems
                    .push_schema("invalid_json", MEMBER, Some(count));
                continue;
            }
        };
        if !value.is_object() {
            state
                .problems
                .push_schema("row_not_object", MEMBER, Some(count));
            continue;
        }
        evidence_row(state, count, value, candidate_groups);
    }
    count
}

/// Verify a schema-1 archive and return the deterministic, redacted report.
pub fn verify(path: &Path) -> Result<Value> {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if extension != "zip" {
        return Err(CliError::input(
            "legacy verify expects a schema-1 .zip export package",
        ));
    }
    let mut package = Package::open(path)?;
    if !package.has_manifest() {
        return Err(CliError::input("manifest.json missing from archive"));
    }
    let manifest_bytes = package.read(MANIFEST)?;
    let manifest: Manifest = serde_json::from_slice(&manifest_bytes).map_err(|_| {
        CliError::input("legacy manifest does not match the supported schema-1 contract")
    })?;
    manifest.validate()?;

    let mut problems = Problems::default();
    let mut counters = Counters::default();
    let mut seen: HashMap<String, EvidenceMeta> = HashMap::new();
    let mut users: HashSet<String> = HashSet::new();
    let mut state_keys: HashSet<(String, String)> = HashSet::new();
    let mut candidate_groups: HashMap<String, u64> = HashMap::new();
    let mut evidence_ok = true;
    let mut checksums_ok = true;
    let mut counts_ok = true;
    let mut schema_ok = true;
    let mut members_report: BTreeMap<String, Value> = BTreeMap::new();

    for name in DATA_MEMBERS {
        let declared_count = manifest.counts[name];
        if !package.present(name) {
            problems.push("member_missing", name, None);
            counts_ok = false;
            schema_ok = false;
            members_report.insert(
                name.to_owned(),
                json!({
                    "present": false,
                    "rows": 0,
                    "declared_rows": declared_count,
                    "checksum_verified": false,
                    "schema_verified": false
                }),
            );
            continue;
        }
        let data = package.read(name)?;
        let actual = format!("{:x}", Sha256::digest(&data));
        let checksum_ok = manifest
            .checksums
            .get(name)
            .is_some_and(|declared| declared.eq_ignore_ascii_case(&actual));
        if !checksum_ok {
            checksums_ok = false;
            problems.push("checksum_mismatch", name, None);
        }
        let before = problems.schema_total;
        let rows = match name {
            "users.ndjson" => iter_rows(name, &data, &mut problems, |row, value, problems| {
                match serde_json::from_value::<UserRow>(value) {
                    Ok(record) => {
                        if !identifier(&record.public_id)
                            || !valid_timestamp(&record.created_at)
                            || !valid_timestamp(&record.updated_at)
                        {
                            schema_problem(&mut *problems, "schema_invalid", name, row);
                            return;
                        }
                        if record
                            .description
                            .as_deref()
                            .is_some_and(|value| value.len() > 4096)
                            || !bounded_optional(record.preferred_language.as_deref(), 64)
                            || !bounded_optional(record.preferred_theme.as_deref(), 64)
                            || record.credential.algorithm.len() > 256
                            || record.credential.hash.len() > 4096
                        {
                            schema_problem(&mut *problems, "schema_invalid", name, row);
                            return;
                        }
                        counters.users += 1;
                        if record.is_admin || record.is_editor {
                            counters.users_with_privileged_flags += 1;
                        }
                        let _ = (
                            &record.username,
                            &record.email,
                            &record.enabled,
                            &record.locked,
                            &record.blacklisted,
                            &record.time_zone_id,
                        );
                        users.insert(record.public_id);
                    }
                    Err(_) => schema_problem(&mut *problems, "schema_invalid", name, row),
                }
            }),
            "groups.ndjson" => iter_rows(name, &data, &mut problems, |row, value, problems| {
                match serde_json::from_value::<GroupRow>(value) {
                    Ok(record) => {
                        if !identifier(&record.public_id)
                            || !valid_timestamp(&record.created_at)
                            || !valid_timestamp(&record.updated_at)
                            || !bounded_text(&record.name, 1024)
                        {
                            schema_problem(&mut *problems, "schema_invalid", name, row);
                            return;
                        }
                        counters.groups += 1;
                    }
                    Err(_) => schema_problem(&mut *problems, "schema_invalid", name, row),
                }
            }),
            "catalog-evidence.ndjson" => {
                let mut state = EvidenceState {
                    seen: &mut seen,
                    counters: &mut counters,
                    evidence_ok: &mut evidence_ok,
                    problems: &mut problems,
                };
                evidence(&data, &mut state, &mut candidate_groups)
            }
            "entity-states.ndjson" => {
                iter_rows(name, &data, &mut problems, |row, value, problems| {
                    match serde_json::from_value::<StateRow>(value) {
                        Ok(record) => {
                            if !matches!(record.entity.as_str(), "artist" | "release" | "track")
                                || !identifier(&record.entity_public_id)
                                || !identifier(&record.user_public_id)
                                || !valid_timestamp(&record.created_at)
                                || !valid_timestamp(&record.updated_at)
                                || record
                                    .last_played_at
                                    .as_deref()
                                    .is_some_and(|value| !valid_timestamp(value))
                                || record.play_count < 0
                            {
                                schema_problem(&mut *problems, "schema_invalid", name, row);
                                return;
                            }
                            counters.states += 1;
                            if record.starred {
                                counters.positive_starred += 1;
                            }
                            if record.hated {
                                counters.positive_hated += 1;
                            }
                            if record.pinned {
                                counters.pinned += 1;
                            }
                            if record.rating > 0 {
                                counters.positive_ratings += 1;
                            }
                            if !users.contains(&record.user_public_id) {
                                counters.states_unknown_user += 1;
                                evidence_ok = false;
                                problems.push("state_unknown_user", name, Some(row));
                            }
                            match seen.get(&record.entity_public_id) {
                                None => {
                                    counters.states_without_evidence += 1;
                                    evidence_ok = false;
                                    problems.push("state_missing_evidence", name, Some(row));
                                }
                                Some(meta) if meta.kind != record.entity => {
                                    counters.states_wrong_kind += 1;
                                    evidence_ok = false;
                                    problems.push("state_kind_mismatch", name, Some(row));
                                }
                                Some(_) => {}
                            }
                            if !state_keys.insert((
                                record.user_public_id.clone(),
                                record.entity_public_id.clone(),
                            )) {
                                counters.duplicate_state_keys += 1;
                                evidence_ok = false;
                                problems.push("duplicate_state_key", name, Some(row));
                            }
                        }
                        Err(_) => schema_problem(&mut *problems, "schema_invalid", name, row),
                    }
                })
            }
            "track-plays.ndjson" => {
                iter_rows(name, &data, &mut problems, |row, value, problems| {
                    match serde_json::from_value::<PlayRow>(value) {
                        Ok(record) => {
                            if !identifier(&record.track_public_id)
                                || !identifier(&record.user_public_id)
                                || !valid_timestamp(&record.played_at)
                                || record.duration_seconds.is_some_and(|value| value < 0)
                            {
                                schema_problem(&mut *problems, "schema_invalid", name, row);
                                return;
                            }
                            counters.plays += 1;
                            if record.completed {
                                counters.plays_completed += 1;
                            }
                            if !users.contains(&record.user_public_id) {
                                counters.plays_unknown_user += 1;
                                evidence_ok = false;
                                problems.push("play_unknown_user", name, Some(row));
                            }
                            match seen.get(&record.track_public_id) {
                                Some(meta) if meta.kind == "track" => {}
                                _ => {
                                    counters.plays_without_evidence += 1;
                                    evidence_ok = false;
                                    problems.push("play_missing_track_evidence", name, Some(row));
                                }
                            }
                        }
                        Err(_) => schema_problem(&mut *problems, "schema_invalid", name, row),
                    }
                })
            }
            _ => {
                // No observed row schema: accept only an empty member.
                let rows = count_rows(name, &data, &mut problems);
                if rows > 0 {
                    counters.unsupported_members.push(name);
                    problems.push_schema("unsupported_member_schema", name, None);
                }
                rows
            }
        };
        let schema_member_ok = problems.schema_total == before;
        schema_ok &= schema_member_ok;
        if rows != declared_count {
            counts_ok = false;
            problems.push("count_mismatch", name, None);
        }
        members_report.insert(
            name.to_owned(),
            json!({
                "present": true,
                "rows": rows,
                "declared_rows": declared_count,
                "checksum_verified": checksum_ok,
                "schema_verified": schema_member_ok
            }),
        );
    }

    counters.repeated_identity_candidates = candidate_groups
        .values()
        .filter(|count| **count > 1)
        .count() as u64;
    counters.unsupported_members.sort_unstable();
    counters.unsupported_members.dedup();

    let verified = problems.total == 0 && checksums_ok && counts_ok && schema_ok && evidence_ok;
    let evidence = json!({
        "catalog_evidence_by_kind": {
            "artist": counters.artists,
            "release": counters.releases,
            "track": counters.tracks
        },
        "state_rows": counters.states,
        "state_rows_without_evidence": counters.states_without_evidence,
        "state_rows_with_wrong_entity_kind": counters.states_wrong_kind,
        "state_rows_with_unknown_user": counters.states_unknown_user,
        "duplicate_state_keys": counters.duplicate_state_keys,
        "play_rows": counters.plays,
        "play_rows_completed": counters.plays_completed,
        "play_rows_without_track_evidence": counters.plays_without_evidence,
        "play_rows_with_unknown_user": counters.plays_unknown_user,
        "positive_starred_rows": counters.positive_starred,
        "positive_hated_rows": counters.positive_hated,
        "pinned_rows": counters.pinned,
        "positive_rating_rows": counters.positive_ratings,
        "duplicate_evidence_public_ids": counters.duplicate_evidence_ids,
        "contradictory_identity_evidence": counters.contradictions,
        "tracks_with_track_mbid": counters.tracks_with_track_mbid,
        "tracks_with_release_mbid": counters.tracks_with_release_mbid,
        "tracks_with_artist_mbid": counters.tracks_with_artist_mbid,
        "tracks_without_provider_id": counters.tracks_without_provider_id,
        "repeated_identity_candidates": counters.repeated_identity_candidates,
        "groups_rows": counters.groups,
        "users_rows": counters.users,
        "users_with_privileged_flags": counters.users_with_privileged_flags
    });
    Ok(json!({
        "format": "legacy_export_schema1_verification",
        "schema_version": manifest.schema_version,
        "generated_at": manifest.generated_at,
        "archive_layout": package.layout(),
        "members": members_report,
        "checksums_verified": checksums_ok,
        "row_counts_verified": counts_ok,
        "schema_verified": schema_ok,
        "evidence_verified": evidence_ok,
        "verified": verified,
        "problem_count": problems.total,
        "problems": problems.items,
        "problems_truncated": problems.total > problems.items.len() as u64,
        "evidence": evidence,
        "reference_only_counts": {
            "play_ques_omitted": manifest.reference_only.play_ques.count,
            "absent_tables": manifest.reference_only.absent_tables.count
        },
        "unsupported_members": counters.unsupported_members,
        "preparation": {
            "status": if verified { "ready_for_authorized_mapping" } else { "not_ready" },
            "unresolved_items": problems.total,
            "canonical_resolution": "not_performed",
            "server_mutated": false
        },
        "manifest_unsigned": true,
        "credentials_imported": false,
        "roles_imported": false,
        "server_mutated": false,
        "api_contract": false
    }))
}

#[cfg(test)]
mod tests {
    use super::{valid_date, valid_timestamp};

    #[test]
    fn timestamp_and_date_validation_matches_the_observed_format() {
        assert!(valid_timestamp("2026-11-24T21:01:57.081161Z"));
        assert!(valid_timestamp("2026-01-01T00:00:00Z"));
        assert!(!valid_timestamp("2026-11-24T21:01:57"));
        assert!(!valid_timestamp("2026-13-24T21:01:57Z"));
        assert!(!valid_timestamp("2026-02-29T21:01:57Z"));
        assert!(!valid_timestamp("2026-11-24T21:01:57.1234567890Z"));
        assert!(valid_timestamp("2024-02-29T21:01:57.1Z"));
        assert!(valid_date("2026-10-01"));
        assert!(valid_date("2024-02-29"));
        assert!(!valid_date("2026-02-29"));
        assert!(!valid_date("2026-1-01"));
        assert!(!valid_date("2026-10-00"));
    }
}
