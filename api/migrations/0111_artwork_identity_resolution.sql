-- Proposed, expiring identity evidence for artwork provider discovery
-- (ADR-0100). This is not an accepted canonical MusicBrainz/Wikidata identifier:
-- accepted identifiers remain in artist_external_identifier and
-- release_external_identifier. Resolution rows are evidence for bounded provider
-- fan-out only and never change catalog metadata.
CREATE TABLE artwork_identity_resolution (
    owner_kind TEXT NOT NULL,
    owner_public_id UUID NOT NULL,
    metadata_fingerprint TEXT NOT NULL,
    provider TEXT NOT NULL,
    status TEXT NOT NULL,
    artist_mbid TEXT,
    release_mbid TEXT,
    release_group_mbid TEXT,
    wikidata_qid TEXT,
    evidence TEXT NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (owner_kind, owner_public_id),
    CONSTRAINT artwork_identity_owner_known CHECK (owner_kind IN ('artist', 'release')),
    CONSTRAINT artwork_identity_status_known CHECK (
        status IN ('proposed', 'ambiguous', 'no_match')
    ),
    CONSTRAINT artwork_identity_provider_length CHECK (
        char_length(btrim(provider)) BETWEEN 1 AND 100
    ),
    CONSTRAINT artwork_identity_evidence_length CHECK (
        char_length(btrim(evidence)) BETWEEN 1 AND 2000
    ),
    CONSTRAINT artwork_identity_has_value CHECK (
        status <> 'proposed'
        OR artist_mbid IS NOT NULL
        OR release_mbid IS NOT NULL
        OR release_group_mbid IS NOT NULL
        OR wikidata_qid IS NOT NULL
    )
);

CREATE INDEX artwork_identity_resolution_expiry_idx
    ON artwork_identity_resolution (expires_at);
