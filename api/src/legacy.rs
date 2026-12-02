//! Legacy C# Track field inventory (S2-01 / MQS-14 / A65).
//!
//! This is a reviewed **mapping contract**, not a copy of the historical table and
//! not a data import. Every legacy property has an explicit native owner,
//! availability classification and note; optional/deferred fields do not block
//! publication. Historical IDs are imported only through namespaced mappings.

use serde::Serialize;

/// Inventory version.
pub const INVENTORY_VERSION: u16 = 1;

/// How a legacy field is reconciled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Disposition {
    /// Stored directly in the named native scope.
    Direct,
    /// Computed from native facts rather than imported as authority.
    Derived,
    /// Accepted when supplied but not required for publication.
    Deferred,
    /// Kept only at the import/adapter boundary (namespaced legacy ids).
    ImportOnly,
    /// Typed external identifier association, never a new provider column.
    ExternalId,
}

/// One reviewed legacy property.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyTrackField {
    /// Legacy C# property/properties.
    pub legacy: &'static str,
    /// Native ownership.
    pub native_ownership: &'static str,
    /// Reconciliation disposition.
    pub disposition: Disposition,
    /// Constraint/derivation note.
    pub note: &'static str,
}

/// The reviewed inventory from architecture 09 §7.1.
pub const TRACK_FIELDS: &[LegacyTrackField] = &[
    LegacyTrackField {
        legacy: "Id",
        native_ownership: "track (public_id/internal key)",
        disposition: Disposition::ImportOnly,
        note: "namespaced legacy mapping; never reuse historical numeric id blindly",
    },
    LegacyTrackField {
        legacy: "ApiKey",
        native_ownership: "legacy identifier mapping",
        disposition: Disposition::ImportOnly,
        note: "opaque adapter key; not a native Track column",
    },
    LegacyTrackField {
        legacy: "AlbumId",
        native_ownership: "release_membership",
        disposition: Disposition::Derived,
        note: "no mandatory single Release FK on Track",
    },
    LegacyTrackField {
        legacy: "Title",
        native_ownership: "track.title",
        disposition: Disposition::Direct,
        note: "preserve Unicode/quotes; 1-1000 chars",
    },
    LegacyTrackField {
        legacy: "TitleSort",
        native_ownership: "track title sort value",
        disposition: Disposition::Direct,
        note: "bounded sort key",
    },
    LegacyTrackField {
        legacy: "TitleNormalized",
        native_ownership: "track title search key",
        disposition: Disposition::Derived,
        note: "derived by the native search-key policy",
    },
    LegacyTrackField {
        legacy: "Genres",
        native_ownership: "fixed canonical genre associations",
        disposition: Disposition::Direct,
        note: "multiple per Track; fixed vocabulary",
    },
    LegacyTrackField {
        legacy: "Moods",
        native_ownership: "normative descriptive associations",
        disposition: Disposition::Deferred,
        note: "optional presentation; never blocks publication",
    },
    LegacyTrackField {
        legacy: "Comment",
        native_ownership: "optional typed textual metadata",
        disposition: Disposition::Deferred,
        note: "limits/locks/visibility apply",
    },
    LegacyTrackField {
        legacy: "Notes",
        native_ownership: "optional typed textual metadata",
        disposition: Disposition::Deferred,
        note: "limits/locks/visibility apply",
    },
    LegacyTrackField {
        legacy: "Description",
        native_ownership: "optional typed textual metadata",
        disposition: Disposition::Deferred,
        note: "limits/locks/visibility apply",
    },
    LegacyTrackField {
        legacy: "ReplayGain",
        native_ownership: "media_asset analysis",
        disposition: Disposition::Deferred,
        note: "units documented; null when unknown",
    },
    LegacyTrackField {
        legacy: "ReplayPeak",
        native_ownership: "media_asset analysis",
        disposition: Disposition::Deferred,
        note: "units documented; null when unknown",
    },
    LegacyTrackField {
        legacy: "ImageCount",
        native_ownership: "derived from image associations",
        disposition: Disposition::Derived,
        note: "explicit vs fallback count semantics",
    },
    LegacyTrackField {
        legacy: "SongNumber",
        native_ownership: "release_membership position",
        disposition: Disposition::Derived,
        note: "membership ordinal/disc, explicit order",
    },
    LegacyTrackField {
        legacy: "SortOrder",
        native_ownership: "release_membership order",
        disposition: Disposition::Derived,
        note: "legacy name only at import boundary",
    },
    LegacyTrackField {
        legacy: "FileName",
        native_ownership: "bounded source provenance",
        disposition: Disposition::ImportOnly,
        note: "name only; custody remains in storage",
    },
    LegacyTrackField {
        legacy: "FileSize",
        native_ownership: "media_asset byte_size",
        disposition: Disposition::Direct,
        note: "verified published bytes",
    },
    LegacyTrackField {
        legacy: "FileHash",
        native_ownership: "media_asset digest",
        disposition: Disposition::Direct,
        note: "legacy hash domain must be named",
    },
    LegacyTrackField {
        legacy: "Lyrics",
        native_ownership: "optional text with provenance/rights",
        disposition: Disposition::Deferred,
        note: "no embedded file payload in DB",
    },
    LegacyTrackField {
        legacy: "PartTitles",
        native_ownership: "track/membership text",
        disposition: Disposition::Deferred,
        note: "ordered parts when intrinsic",
    },
    LegacyTrackField {
        legacy: "Duration",
        native_ownership: "media_asset duration_ms",
        disposition: Disposition::Direct,
        note: "integral milliseconds; API converts",
    },
    LegacyTrackField {
        legacy: "SamplingRate",
        native_ownership: "media_asset sample_rate_hz",
        disposition: Disposition::Direct,
        note: "unknown distinct from zero",
    },
    LegacyTrackField {
        legacy: "BitRate",
        native_ownership: "verified asset/source facts",
        disposition: Disposition::Deferred,
        note: "not a quality verdict",
    },
    LegacyTrackField {
        legacy: "BitDepth",
        native_ownership: "verified asset/source facts",
        disposition: Disposition::Deferred,
        note: "not applicable for lossy sources",
    },
    LegacyTrackField {
        legacy: "ChannelCount",
        native_ownership: "media_asset channel_count",
        disposition: Disposition::Direct,
        note: "unknown distinct from zero",
    },
    LegacyTrackField {
        legacy: "IsVbr",
        native_ownership: "verified asset/source facts",
        disposition: Disposition::Deferred,
        note: "measured, not inferred from extension",
    },
    LegacyTrackField {
        legacy: "BPM",
        native_ownership: "optional analysis with source/confidence",
        disposition: Disposition::Deferred,
        note: "nullable; no request-path computation",
    },
    LegacyTrackField {
        legacy: "ContentType",
        native_ownership: "verified media MIME/type",
        disposition: Disposition::Direct,
        note: "not extension-derived authority",
    },
    LegacyTrackField {
        legacy: "IsLocked",
        native_ownership: "scoped field/asset locks",
        disposition: Disposition::Direct,
        note: "translate legacy meaning; report unsupported scope",
    },
    LegacyTrackField {
        legacy: "CreatedAt",
        native_ownership: "entity lifecycle timestamp",
        disposition: Disposition::Direct,
        note: "legacy date distinct from ingestion time",
    },
    LegacyTrackField {
        legacy: "LastUpdatedAt",
        native_ownership: "entity metadata revision/time",
        disposition: Disposition::Direct,
        note: "native revision semantics",
    },
    LegacyTrackField {
        legacy: "LastMetaDataUpdatedAt",
        native_ownership: "assessment/metadata time",
        disposition: Disposition::Direct,
        note: "legacy date preserved with provenance",
    },
    LegacyTrackField {
        legacy: "Tags",
        native_ownership: "bounded normalized tag associations",
        disposition: Disposition::Direct,
        note: "original display values retained where required",
    },
    LegacyTrackField {
        legacy: "AlternateNames",
        native_ownership: "bounded alias associations",
        disposition: Disposition::Direct,
        note: "scoped; equal names are candidates",
    },
    LegacyTrackField {
        legacy: "LastPlayedAt",
        native_ownership: "authorized listener history",
        disposition: Disposition::Deferred,
        note: "S4 user-state import; distinguishes coverage",
    },
    LegacyTrackField {
        legacy: "PlayedCount",
        native_ownership: "authorized listener aggregates",
        disposition: Disposition::Deferred,
        note: "not intrinsic Track quality",
    },
    LegacyTrackField {
        legacy: "CalculatedRating",
        native_ownership: "authorized listener rating/aggregate",
        disposition: Disposition::Deferred,
        note: "derived; not intrinsic quality",
    },
    LegacyTrackField {
        legacy: "ItunesId",
        native_ownership: "typed external identifier",
        disposition: Disposition::ExternalId,
        note: "provider namespace",
    },
    LegacyTrackField {
        legacy: "AmgId",
        native_ownership: "typed external identifier",
        disposition: Disposition::ExternalId,
        note: "provider namespace",
    },
    LegacyTrackField {
        legacy: "DiscogsId",
        native_ownership: "typed external identifier",
        disposition: Disposition::ExternalId,
        note: "provider namespace",
    },
    LegacyTrackField {
        legacy: "WikiDataId",
        native_ownership: "typed external identifier",
        disposition: Disposition::ExternalId,
        note: "provider namespace",
    },
    LegacyTrackField {
        legacy: "MusicBrainzId",
        native_ownership: "typed external identifier",
        disposition: Disposition::ExternalId,
        note: "provider/entity/kind namespace",
    },
    LegacyTrackField {
        legacy: "LastFmId",
        native_ownership: "typed external identifier",
        disposition: Disposition::ExternalId,
        note: "provider namespace",
    },
    LegacyTrackField {
        legacy: "SpotifyId",
        native_ownership: "typed external identifier",
        disposition: Disposition::ExternalId,
        note: "provider namespace",
    },
    LegacyTrackField {
        legacy: "DeezerId",
        native_ownership: "typed external identifier",
        disposition: Disposition::ExternalId,
        note: "provider namespace",
    },
];

/// Validate the inventory for duplicate/blank entries and complete ownership.
///
/// # Errors
/// Returns a human-readable defect list; an empty vector means the inventory is
/// structurally valid.
#[must_use]
pub fn validate_inventory() -> Vec<String> {
    let mut defects = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for field in TRACK_FIELDS {
        if !seen.insert(field.legacy) {
            defects.push(format!("duplicate legacy property {}", field.legacy));
        }
        if field.native_ownership.trim().is_empty() || field.note.trim().is_empty() {
            defects.push(format!("blank ownership/note for {}", field.legacy));
        }
    }
    defects
}

/// Inventory response.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryResponse {
    /// Version.
    pub inventory_version: u16,
    /// Fields.
    pub fields: &'static [LegacyTrackField],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inventory_is_complete_and_structurally_valid() {
        assert_eq!(validate_inventory().len(), 0);
        assert!(TRACK_FIELDS.len() >= 40);
        for required in ["Id", "AlbumId", "Title", "MusicBrainzId", "LastPlayedAt"] {
            assert!(
                TRACK_FIELDS.iter().any(|field| field.legacy == required),
                "missing {required}"
            );
        }
        assert!(
            TRACK_FIELDS
                .iter()
                .any(|field| field.disposition == Disposition::ExternalId)
        );
    }
}
