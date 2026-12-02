-- S5-03/D3 — Explicit, revocable public shares.
--
-- A share is an explicit owner action naming one playlist, Release or Track. The
-- recipient token is 256-bit entropy stored only as a SHA-256 digest, so a
-- database read cannot reproduce a working link. Expiry, a bounded use budget and
-- revocation are enforced on every access, and only the explicitly shared scope is
-- visible — never the owner's Catalog, favorites, ratings, history or preferences.

CREATE TABLE public_share (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id UUID NOT NULL,
    account_id BIGINT NOT NULL REFERENCES account (id),
    target_kind TEXT NOT NULL,
    target_public_id UUID NOT NULL,
    token_digest TEXT NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    max_uses INTEGER,
    use_count INTEGER NOT NULL DEFAULT 0,
    revoked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_used_at TIMESTAMPTZ,
    CONSTRAINT public_share_public_id_unique UNIQUE (public_id),
    CONSTRAINT public_share_token_unique UNIQUE (token_digest),
    CONSTRAINT public_share_kind_known CHECK (target_kind IN ('playlist', 'release', 'track')),
    CONSTRAINT public_share_digest_shape CHECK (token_digest ~ '^[0-9a-f]{64}$'),
    CONSTRAINT public_share_expiry_after_creation CHECK (expires_at > created_at),
    CONSTRAINT public_share_max_uses_positive CHECK (max_uses IS NULL OR max_uses >= 1),
    CONSTRAINT public_share_use_count_nonnegative CHECK (use_count >= 0),
    CONSTRAINT public_share_use_count_bounded CHECK (
        max_uses IS NULL OR use_count <= max_uses
    )
);

CREATE INDEX public_share_account_idx ON public_share (account_id, id);
CREATE INDEX public_share_active_idx ON public_share (expires_at) WHERE revoked_at IS NULL;

-- A small bounded access ledger supports abuse review without unbounded telemetry.
-- Rows are pruned by the Cleanup job after 30 days.
CREATE TABLE public_share_access (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    share_id BIGINT NOT NULL REFERENCES public_share (id),
    kind TEXT NOT NULL,
    track_public_id UUID,
    occurred_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT public_share_access_kind_known CHECK (kind IN ('metadata', 'stream')),
    CONSTRAINT public_share_access_retention CHECK (occurred_at > now() - interval '30 days')
);

CREATE INDEX public_share_access_share_idx ON public_share_access (share_id, occurred_at);
