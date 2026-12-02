-- S2-01 — Editorial locks, scoped match decisions and reversible Track merges.
--
-- All columns are scalar metadata or references to canonical rows. No binary
-- payload, provider body or media is stored here.

-- A field lock protects one canonical field from later automatic enrichment. A
-- released lock remains as auditable history. The active row per field is unique.
CREATE TABLE track_field_lock (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    track_id BIGINT NOT NULL REFERENCES track (id),
    field TEXT NOT NULL,
    locked_value TEXT NOT NULL,
    actor TEXT NOT NULL,
    reason TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    released_at TIMESTAMPTZ,
    CONSTRAINT track_field_lock_field_known CHECK (field IN ('title', 'track_artist_credits')),
    CONSTRAINT track_field_lock_value_length CHECK (char_length(locked_value) BETWEEN 1 AND 4000),
    CONSTRAINT track_field_lock_actor_length CHECK (char_length(btrim(actor)) BETWEEN 1 AND 200),
    CONSTRAINT track_field_lock_reason_length CHECK (char_length(btrim(reason)) BETWEEN 1 AND 500)
);

CREATE UNIQUE INDEX track_field_lock_active_unique
    ON track_field_lock (track_id, field) WHERE released_at IS NULL;

CREATE TABLE release_field_lock (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    release_id BIGINT NOT NULL REFERENCES release (id),
    field TEXT NOT NULL,
    locked_value TEXT NOT NULL,
    actor TEXT NOT NULL,
    reason TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    released_at TIMESTAMPTZ,
    CONSTRAINT release_field_lock_field_known CHECK (
        field IN ('title', 'original_year', 'main_artist', 'classification')
    ),
    CONSTRAINT release_field_lock_value_length CHECK (char_length(locked_value) BETWEEN 1 AND 4000),
    CONSTRAINT release_field_lock_actor_length CHECK (char_length(btrim(actor)) BETWEEN 1 AND 200),
    CONSTRAINT release_field_lock_reason_length CHECK (char_length(btrim(reason)) BETWEEN 1 AND 500)
);

CREATE UNIQUE INDEX release_field_lock_active_unique
    ON release_field_lock (release_id, field) WHERE released_at IS NULL;

CREATE TABLE artist_field_lock (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    artist_id BIGINT NOT NULL REFERENCES artist (id),
    field TEXT NOT NULL,
    locked_value TEXT NOT NULL,
    actor TEXT NOT NULL,
    reason TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    released_at TIMESTAMPTZ,
    CONSTRAINT artist_field_lock_field_known CHECK (field IN ('display_name', 'kind')),
    CONSTRAINT artist_field_lock_value_length CHECK (char_length(locked_value) BETWEEN 1 AND 4000),
    CONSTRAINT artist_field_lock_actor_length CHECK (char_length(btrim(actor)) BETWEEN 1 AND 200),
    CONSTRAINT artist_field_lock_reason_length CHECK (char_length(btrim(reason)) BETWEEN 1 AND 500)
);

CREATE UNIQUE INDEX artist_field_lock_active_unique
    ON artist_field_lock (artist_id, field) WHERE released_at IS NULL;

-- An explicit asset lock means automatic preferred-audio policy must not switch
-- the Track's preferred asset until an editor releases it.
CREATE TABLE track_asset_lock (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    track_id BIGINT NOT NULL REFERENCES track (id),
    actor TEXT NOT NULL,
    reason TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    released_at TIMESTAMPTZ,
    CONSTRAINT track_asset_lock_actor_length CHECK (char_length(btrim(actor)) BETWEEN 1 AND 200),
    CONSTRAINT track_asset_lock_reason_length CHECK (char_length(btrim(reason)) BETWEEN 1 AND 500)
);

CREATE UNIQUE INDEX track_asset_lock_active_unique
    ON track_asset_lock (track_id) WHERE released_at IS NULL;

-- Scoped negative/positive match decisions. Scope is a provider/candidate
-- namespace and value, not a global claim about a string. The subject is a
-- canonical entity public identifier.
CREATE TABLE match_decision (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    scope_namespace TEXT NOT NULL,
    scope_value TEXT NOT NULL,
    subject_kind TEXT NOT NULL,
    subject_public_id UUID NOT NULL,
    decision TEXT NOT NULL,
    evidence_ref TEXT,
    actor TEXT NOT NULL,
    reason TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT match_decision_public_id_unique UNIQUE (public_id),
    CONSTRAINT match_decision_kind_known CHECK (subject_kind IN ('artist', 'release', 'track')),
    CONSTRAINT match_decision_value_known CHECK (decision IN ('accept', 'reject')),
    CONSTRAINT match_decision_scope_length CHECK (
        char_length(btrim(scope_namespace)) BETWEEN 1 AND 200
        AND char_length(btrim(scope_value)) BETWEEN 1 AND 500
    ),
    CONSTRAINT match_decision_actor_length CHECK (char_length(btrim(actor)) BETWEEN 1 AND 200),
    CONSTRAINT match_decision_reason_length CHECK (char_length(btrim(reason)) BETWEEN 1 AND 500),
    CONSTRAINT match_decision_scope_unique UNIQUE (
        scope_namespace, scope_value, subject_kind, subject_public_id
    )
);

-- One applied merge of Track identities. The journal is enough to reverse the
-- merge within the supported window; it is not an unbounded change history.
CREATE TABLE track_merge (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    from_track_id BIGINT NOT NULL REFERENCES track (id),
    to_track_id BIGINT NOT NULL REFERENCES track (id),
    from_preferred_asset_id BIGINT REFERENCES media_asset (id),
    to_preferred_asset_id BIGINT REFERENCES media_asset (id),
    actor TEXT NOT NULL,
    reason TEXT NOT NULL,
    merged_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    reversed_at TIMESTAMPTZ,
    reversed_by TEXT,
    reversed_reason TEXT,
    CONSTRAINT track_merge_public_id_unique UNIQUE (public_id),
    CONSTRAINT track_merge_not_self CHECK (from_track_id <> to_track_id),
    CONSTRAINT track_merge_reversal_time CHECK (reversed_at IS NULL OR reversed_at >= merged_at),
    CONSTRAINT track_merge_actor_length CHECK (char_length(btrim(actor)) BETWEEN 1 AND 200),
    CONSTRAINT track_merge_reason_length CHECK (char_length(btrim(reason)) BETWEEN 1 AND 500),
    CONSTRAINT track_merge_reversed_by_length CHECK (
        reversed_by IS NULL OR char_length(btrim(reversed_by)) BETWEEN 1 AND 200
    ),
    CONSTRAINT track_merge_reversed_reason_length CHECK (
        reversed_reason IS NULL OR char_length(btrim(reversed_reason)) BETWEEN 1 AND 500
    )
);

-- A Track can be the source of at most one active merge.
CREATE UNIQUE INDEX track_merge_active_from_unique
    ON track_merge (from_track_id) WHERE reversed_at IS NULL;

-- Canonical references reassigned by the merge, recorded for reversal.
CREATE TABLE track_merge_reference (
    merge_id BIGINT NOT NULL REFERENCES track_merge (id),
    kind TEXT NOT NULL,
    reference_id BIGINT NOT NULL,
    CONSTRAINT track_merge_reference_kind_known CHECK (
        kind IN ('membership', 'asset', 'credit', 'listening_event')
    ),
    CONSTRAINT track_merge_reference_primary_key PRIMARY KEY (merge_id, kind, reference_id)
);

-- A source credit that duplicates an Artist/role already on the survivor is
-- coalesced on merge but journaled so a split can restore it.
CREATE TABLE track_merge_dropped_credit (
    merge_id BIGINT NOT NULL REFERENCES track_merge (id),
    artist_id BIGINT NOT NULL REFERENCES artist (id),
    role TEXT NOT NULL,
    position SMALLINT NOT NULL,
    billing_text TEXT,
    CONSTRAINT track_merge_dropped_credit_primary_key PRIMARY KEY (merge_id, artist_id, role),
    CONSTRAINT track_merge_dropped_credit_position_range CHECK (position BETWEEN 1 AND 1000)
);

-- Favorites are keyed by account and Track. When the survivor already had a
-- favorite, the source row is removed; the account and original timestamp are
-- journaled so a supported reversal can restore it.
CREATE TABLE track_merge_favorite (
    merge_id BIGINT NOT NULL REFERENCES track_merge (id),
    account_id BIGINT NOT NULL REFERENCES account (id),
    favorited_at TIMESTAMPTZ NOT NULL,
    moved BOOLEAN NOT NULL,
    CONSTRAINT track_merge_favorite_primary_key PRIMARY KEY (merge_id, account_id)
);
