#!/usr/bin/env python3
"""Shared duplicate-artist detection, entity-distinction, and merge-protection library.

Used identically by both `detect-duplicate-artists.py` and `merge-duplicate-artists.py`
so detection and execution never diverge on normalization, cannot-merge constraints,
or entity-distinction rules (ADR-0007, ADR-0063).

Permanent governing principle:
  A canonical Artist represents a distinct musical entity, not necessarily a distinct
  human being. Identity equivalence and Artist-to-Artist relationships are separate.
"""

from __future__ import annotations

import hashlib
import math
import re
import unicodedata
from collections import defaultdict
from dataclasses import dataclass, field
from pathlib import Path

# Tiers in strict precedence order: related/distinct always override numeric similarity.
TIER_HIGH = "tier1_high"
TIER_REVIEW = "tier2_review"
TIER_RELATED = "tier3_related"
TIER_DISTINCT = "tier4_distinct"

ACTION_MERGE = "MERGE"
ACTION_REVIEW = "REVIEW"
ACTION_KEEP_SEPARATE = "KEEP_SEPARATE"
ACTION_SKIP = "SKIP"

# Escape sequences occasionally leaked from filesystem/import tags (e.g. Ah__x21 -> Ah!).
_HEX_ESCAPE_RE = re.compile(r"__x([0-9a-fA-F]{2})")
# Trailing disambiguation parentheticals like "(US)", "(UK)", "(AR)", "(2)", "(에이티즈)".
_TRAILING_DISAMBIG_RE = re.compile(r"\s*\(([^()]{1,40})\)\s*$")
_DISAMBIG_CODE_RE = re.compile(r"^[A-Za-z]{2,3}$|^\d{1,2}$")
# Unicode dash/hyphen variants.
_DASH_RE = re.compile(r"[\u2010\u2011\u2012\u2013\u2014\u2015\u2212\uFE58\uFE63\uFF0D-]")
# Apostrophe / quote variants.
_QUOTE_RE = re.compile(r"[\u2018\u2019\u201A\u201B\u02BC\u02B9`´']")
# Split-release indicators in release titles.
_SPLIT_TITLE_RE = re.compile(r"\(\s*split\s*\)|\bsplit\b", re.IGNORECASE)

# Explicit suffixes that indicate a distinct musical entity (backing band, ensemble,
# project) when appended to a core Artist name.
# Note: `feat.` / `ft.` / `featuring` are compound track/release credits, NOT side projects!
ENTITY_SUFFIX_PATTERNS: tuple[tuple[re.Pattern[str], str], ...] = (
    # "Artist & The Backing Band" / "Artist and The Backing Band" / "Artist & His/Her ..."
    (
        re.compile(
            r"^(?P<base>.+?)\s+(?:&|and|\+|with)\s+(?:the|his|her|their)\s+.+$",
            re.IGNORECASE,
        ),
        "backing_band_of",
    ),
    # "Artist Band / Project / Trio / Quartet / Quintet / Orchestra / Ensemble / Experience / Group"
    (
        re.compile(
            r"^(?P<base>.+?)\s+(?:band|project|trio|quartet|quintet|sextet|"
            r"orchestra|ensemble|experience|group|choir|symphony|philharmonic|"
            r"all[\s-]*stars)$",
            re.IGNORECASE,
        ),
        "side_project_of",
    ),
)

# Featured-artist marker in a billing string (compound credit, never a side project).
_FEATURED_MARKER_RE = re.compile(r"\b(?:feat\.?|ft\.?|featuring)\b", re.IGNORECASE)

# Identity-bearing punctuation that frequently distinguishes distinct artists when no
# shared releases exist (e.g. Frost* vs Frost, Therapy? vs Therapy, Free!! vs Free, God? vs God).
_IDENTITY_PUNCT_RE = re.compile(r"[?!*$']")

# Short names below this threshold require shared-release evidence for tier1_high.
MIN_UNSHARED_TIER1_LEN = 6

# Compound-billing separators that denote multiple independent participating Artists.
_COMPOUND_SPLIT_RE = re.compile(
    r"\s*(?:/|\s+&\s+|\s+and\s+|\s+x\s+|\s+vs\.?\s+|\s+feat\.?\s+|\s+ft\.?\s+|"
    r"\s+featuring\s+|\s+with\s+|\s*,\s*)\s*",
    re.IGNORECASE,
)

# Short names that should never auto-receive ingestion aliases (high homonym risk).
MIN_ALIAS_KEY_LEN = 4

# Generic release titles that appear across many unrelated artists (down-weighted).
GENERIC_RELEASE_THRESHOLD = 10


@dataclass(frozen=True)
class ArtistRecord:
    """Snapshot of one active canonical Artist row plus reference counts."""

    id: int
    public_id: str
    display_name: str
    name_key: str
    kind: str
    sort_name: str | None
    system_key: str | None
    revision: int
    release_count: int = 0
    track_credit_count: int = 0
    release_credit_count: int = 0
    alias_count: int = 0
    external_id_count: int = 0
    field_lock_count: int = 0
    favorite_count: int = 0
    rating_count: int = 0
    dislike_count: int = 0
    pin_count: int = 0
    artwork_count: int = 0
    playlist_count: int = 0
    redirect_in_count: int = 0
    redirect_out_count: int = 0
    import_item_count: int = 0
    unresolved_count: int = 0
    dropped_credit_count: int = 0
    relationship_count: int = 0

    @property
    def is_system(self) -> bool:
        return self.system_key is not None or self.kind == "system"

    @property
    def total_non_catalog_refs(self) -> int:
        return (
            self.alias_count
            + self.external_id_count
            + self.field_lock_count
            + self.favorite_count
            + self.rating_count
            + self.dislike_count
            + self.pin_count
            + self.artwork_count
            + self.playlist_count
            + self.redirect_in_count
            + self.redirect_out_count
            + self.import_item_count
            + self.unresolved_count
            + self.dropped_credit_count
            + self.relationship_count
        )


@dataclass(frozen=True)
class ReleaseRecord:
    """Snapshot of one active canonical Release row."""

    id: int
    main_artist_id: int
    title: str
    canonical_title_key: str
    original_year: int | None
    release_kind: str
    classification: str


@dataclass(frozen=True)
class ExternalIdRecord:
    """Accepted external identifier attached to an Artist."""

    artist_id: int
    namespace: str
    value: str


@dataclass(frozen=True)
class PairEvaluation:
    """Multi-signal evaluation result for two distinct active Artists."""

    artist_a_id: int
    artist_b_id: int
    tier: str
    default_action: str
    cannot_merge: bool
    signals: tuple[str, ...]
    lev_dist: int | None
    lev_ratio: float
    shared_releases: int
    shared_same_year: int
    shared_tracks: int
    sample_shared_titles: tuple[str, ...]
    ext_id_conflict: bool
    proposed_relationship_type: str | None = None
    relationship_source_id: int | None = None
    relationship_target_id: int | None = None
    is_compound_credit_candidate: bool = False
    risk_flags: tuple[str, ...] = ()
    review_priority: str = ""
    notes: str = ""


@dataclass
class ClusterPlanRow:
    """One proposed merge edge (loser -> winner) in duplicate-artists-plan.csv."""

    action: str
    tier: str
    review_priority: str
    cluster_id: str
    winner_id: int
    winner_public_id: str
    winner_name: str
    proposed_display_name: str
    rename_required: bool
    display_name_confidence: str
    display_name_evidence: str
    winner_revision: int
    winner_releases: int
    winner_credits: int
    loser_id: int
    loser_public_id: str
    loser_name: str
    loser_revision: int
    loser_releases: int
    loser_credits: int
    add_alias: bool
    alias_conflict: str
    ext_id_conflict: bool
    risk_flags: str
    lev_dist: int | None
    lev_ratio: float
    shared_releases: int
    shared_same_year: int
    shared_tracks: int
    signals: str
    sample_shared_titles: str
    review_notes: str


@dataclass
class DetectionContext:
    """All read-only snapshot data required for detection and merge validation."""

    artists: dict[int, ArtistRecord]
    releases_by_artist: dict[int, list[ReleaseRecord]] = field(default_factory=dict)
    external_ids_by_artist: dict[int, list[ExternalIdRecord]] = field(default_factory=dict)
    aliases_by_key_scope: dict[tuple[str, str], set[int]] = field(default_factory=dict)
    verified_relationships: set[tuple[int, int]] = field(default_factory=set)
    # Optional track-title overlap lookup: (min(a,b), max(a,b)) -> shared track count
    shared_track_counts: dict[tuple[int, int], int] = field(default_factory=dict)


def decode_hex_escapes(text: str) -> str:
    """Decode filesystem-escaped hex sequences like `__x21` -> `!`."""
    return _HEX_ESCAPE_RE.sub(lambda m: chr(int(m.group(1), 16)), text)


def has_hex_escape(text: str) -> bool:
    return bool(_HEX_ESCAPE_RE.search(text))


def normalize_unicode_soft_key(name: str) -> str:
    """Unicode-preserving punctuation/spacing/dash/ampersand normalization.

    Preserves non-Latin scripts (CJK, Cyrillic, Greek, Hangul, etc.) and preserves
    diacritics so diacritic folding is tracked explicitly as its own signal.
    """
    text = unicodedata.normalize("NFKC", decode_hex_escapes(name)).strip().lower()
    text = _DASH_RE.sub(" ", text)
    text = _QUOTE_RE.sub("", text)
    text = re.sub(r"\s*&\s*|\s+\+\s+", " and ", text)
    # Replace punctuation/symbols/control characters with spaces while keeping all
    # Unicode letters (\w is Unicode-aware in Python 3) and digits.
    chars: list[str] = []
    for ch in text:
        cat = unicodedata.category(ch)
        if cat[0] in ("L", "N"):
            chars.append(ch)
        elif cat == "Mn":
            # Keep combining marks attached to their base letter.
            chars.append(ch)
        else:
            chars.append(" ")
    return " ".join("".join(chars).split())


def fold_diacritics(text: str) -> str:
    """Strip combining diacritic marks (NFKD) while preserving non-Latin scripts."""
    decomposed = unicodedata.normalize("NFKD", text)
    stripped = "".join(ch for ch in decomposed if unicodedata.category(ch) != "Mn")
    return " ".join(stripped.split())


def strip_leading_the(soft_key: str) -> str:
    """Remove a leading 'the ' article from a soft key."""
    if soft_key.startswith("the ") and len(soft_key) > 4:
        return soft_key[4:]
    return soft_key


def strip_trailing_disambiguation(name: str) -> tuple[str, str | None]:
    """Strip trailing disambiguation parenthetical like '(US)', '(AR)', '(에이티즈)'."""
    match = _TRAILING_DISAMBIG_RE.search(name)
    if not match:
        return name, None
    inner = match.group(1).strip()
    base = name[: match.start()].strip()
    if not base:
        return name, None
    # Treat as disambiguation if it's a country/number code OR non-Latin script tag
    # (e.g. Korean name in parens after Latin artist name).
    has_non_latin = any(ord(c) > 0x024F and unicodedata.category(c).startswith("L") for c in inner)
    if _DISAMBIG_CODE_RE.match(inner) or has_non_latin:
        return base, inner
    return name, None


def comma_invert(name: str) -> str | None:
    """Invert 'Last, First' -> 'First Last' or 'Beatles, The' -> 'The Beatles'.

    Returns None if the string does not have a single clean comma inversion.
    """
    if name.count(",") != 1:
        return None
    left, right = (part.strip() for part in name.split(",", 1))
    if not left or not right:
        return None
    # Avoid inverting multi-artist lists or generational/title suffixes (", Jr.", ", Sr.", ", the ...").
    if re.search(r"^(?:jr\.?|sr\.?|ii|iii|iv|the\s+.+)$", right, re.IGNORECASE):
        return None
    if re.search(r"\s+(?:&|and|feat\.?|ft\.?|x)\s+|/", right, re.IGNORECASE):
        return None
    if re.search(r"\s+(?:&|and|feat\.?|ft\.?|x)\s+|/", left, re.IGNORECASE):
        return None
    return f"{right} {left}"


def sorted_tokens_key(soft_key: str) -> str:
    """Token-order-invariant key for 2+ word names."""
    tokens = soft_key.split()
    if len(tokens) < 2:
        return soft_key
    return " ".join(sorted(tokens))


def split_compound_participants(name: str) -> list[str]:
    """Split a compound billing string into normalized participant tokens."""
    # Do not treat a single "Last, First" or "Name, The" as a multi-artist compound.
    if comma_invert(name) is not None and not re.search(
        r"/|\s+(?:&|and|x|vs\.?|feat\.?|ft\.?|featuring|with)\s+", name, re.IGNORECASE
    ):
        return [normalize_unicode_soft_key(name)]
    parts = [normalize_unicode_soft_key(p) for p in _COMPOUND_SPLIT_RE.split(name)]
    return [p for p in parts if p]


def is_compound_billing(name: str) -> bool:
    """True when `name` appears to list multiple participating Artists."""
    # Explicit "X & The Y" is a backing-band/group name, not a multi-artist credit list.
    for pattern, _ in ENTITY_SUFFIX_PATTERNS:
        if pattern.match(name.strip()):
            return False
    return len(split_compound_participants(name)) >= 2


def damerau_levenshtein(a: str, b: str, max_dist: int = 3) -> int:
    """Optimal String Alignment (Damerau-Levenshtein) distance with early exit."""
    if a == b:
        return 0
    len_a, len_b = len(a), len(b)
    if abs(len_a - len_b) > max_dist:
        return max_dist + 1
    if len_a == 0:
        return len_b
    if len_b == 0:
        return len_a

    prev_prev: list[int] | None = None
    prev = list(range(len_b + 1))
    for i in range(1, len_a + 1):
        curr = [i] + [0] * len_b
        row_min = i
        ch_a = a[i - 1]
        for j in range(1, len_b + 1):
            cost = 0 if ch_a == b[j - 1] else 1
            val = min(
                prev[j] + 1,  # deletion
                curr[j - 1] + 1,  # insertion
                prev[j - 1] + cost,  # substitution
            )
            if (
                prev_prev is not None
                and i > 1
                and j > 1
                and ch_a == b[j - 2]
                and a[i - 2] == b[j - 1]
            ):
                trans = prev_prev[j - 2] + 1
                if trans < val:
                    val = trans
            curr[j] = val
            if val < row_min:
                row_min = val
        if row_min > max_dist:
            return max_dist + 1
        prev_prev = prev
        prev = curr
    return prev[len_b]


def best_edit_distance(a_name: str, b_name: str, max_dist: int = 3) -> tuple[int, float, bool]:
    """Compute best Damerau-Levenshtein distance across normal and comma-inverted forms.

    Returns (best_dist, ratio, matched_via_inversion).
    """
    a_soft = fold_diacritics(normalize_unicode_soft_key(a_name))
    b_soft = fold_diacritics(normalize_unicode_soft_key(b_name))
    best_d = damerau_levenshtein(a_soft, b_soft, max_dist=max_dist)
    best_max = max(len(a_soft), len(b_soft), 1)
    via_inv = False

    a_inv = comma_invert(a_name)
    if a_inv:
        a_inv_soft = fold_diacritics(normalize_unicode_soft_key(a_inv))
        d = damerau_levenshtein(a_inv_soft, b_soft, max_dist=max_dist)
        if d < best_d:
            best_d = d
            best_max = max(len(a_inv_soft), len(b_soft), 1)
            via_inv = True

    b_inv = comma_invert(b_name)
    if b_inv:
        b_inv_soft = fold_diacritics(normalize_unicode_soft_key(b_inv))
        d = damerau_levenshtein(a_soft, b_inv_soft, max_dist=max_dist)
        if d < best_d:
            best_d = d
            best_max = max(len(a_soft), len(b_inv_soft), 1)
            via_inv = True

    if best_d > max_dist:
        ratio = 0.0
    else:
        ratio = round(max(0.0, 1.0 - (best_d / best_max)), 4)
    return best_d, ratio, via_inv


def classify_entity_distinction(
    a: ArtistRecord, b: ArtistRecord
) -> tuple[str, str, int, int, str] | None:
    """Determine if two Artists represent distinct musical entities that MUST stay separate.

    Returns `(kind, proposed_rel_type, source_id, target_id, reason)` or `None`.
    Shared identically by detection and merge execution so CSV edits cannot bypass protection.
    """
    a_soft = fold_diacritics(normalize_unicode_soft_key(a.display_name))
    b_soft = fold_diacritics(normalize_unicode_soft_key(b.display_name))
    if not a_soft or not b_soft or a_soft == b_soft:
        return None

    # 1. Backing band / project / ensemble suffix check in either direction.
    #    e.g. "Colin Hay Band" -> "Colin Hay" (backing_band_of / side_project_of)
    #    e.g. "Bob Marley & The Wailers" -> "Bob Marley" (backing_band_of)
    #    e.g. "Devin Townsend Project" -> "Devin Townsend" (side_project_of)
    for entity, base_candidate, base_soft in (
        (a, b, b_soft),
        (b, a, a_soft),
    ):
        for pattern, rel_type in ENTITY_SUFFIX_PATTERNS:
            m = pattern.match(entity.display_name.strip())
            if not m:
                continue
            extracted_base = fold_diacritics(normalize_unicode_soft_key(m.group("base")))
            if extracted_base == base_soft or strip_leading_the(
                extracted_base
            ) == strip_leading_the(base_soft):
                # "Artist Band" is a backing band when entity name ends with "band".
                effective_rel = rel_type
                if entity.display_name.strip().lower().endswith(" band"):
                    effective_rel = "backing_band_of"
                return (
                    "distinct_musical_entity",
                    effective_rel,
                    entity.id,
                    base_candidate.id,
                    f"'{entity.display_name}' is a distinct backing band/project of "
                    f"'{base_candidate.display_name}'",
                )

    # 2. Compound collaboration vs single participating Artist.
    #    e.g. "George Jones & Tammy Wynette" vs "George Jones"
    #    e.g. "Busta Rhymes & J Dilla" vs "Busta Rhymes"
    parts_a = split_compound_participants(a.display_name)
    parts_b = split_compound_participants(b.display_name)
    set_a = {fold_diacritics(p) for p in parts_a}
    set_b = {fold_diacritics(p) for p in parts_b}

    if len(set_a) == 1 and len(set_b) >= 2 and a_soft in set_b:
        src, tgt = (a.id, b.id) if a.id < b.id else (b.id, a.id)
        return (
            "compound_participant",
            "collaborates_with",
            src,
            tgt,
            f"'{a.display_name}' is one participant in compound billing '{b.display_name}'",
        )
    if len(set_b) == 1 and len(set_a) >= 2 and b_soft in set_a:
        src, tgt = (a.id, b.id) if a.id < b.id else (b.id, a.id)
        return (
            "compound_participant",
            "collaborates_with",
            src,
            tgt,
            f"'{b.display_name}' is one participant in compound billing '{a.display_name}'",
        )

    return None


def has_conflicting_external_ids(
    a_id: int, b_id: int, ext_by_artist: dict[int, list[ExternalIdRecord]]
) -> bool:
    """True when both Artists have accepted external IDs in the same namespace with different values.

    Note: absence of external IDs is NEVER positive identity evidence.
    """
    a_ids = ext_by_artist.get(a_id, [])
    b_ids = ext_by_artist.get(b_id, [])
    if not a_ids or not b_ids:
        return False
    a_map: dict[str, set[str]] = defaultdict(set)
    for rec in a_ids:
        a_map[rec.namespace].add(rec.value)
    for rec in b_ids:
        if rec.namespace in a_map and rec.value not in a_map[rec.namespace]:
            return True
    return False


def compute_release_title_artist_counts(
    releases_by_artist: dict[int, list[ReleaseRecord]],
) -> dict[str, int]:
    """Count how many distinct active Artists hold each canonical_title_key."""
    by_title: dict[str, set[int]] = defaultdict(set)
    for aid, rels in releases_by_artist.items():
        for rel in rels:
            if rel.canonical_title_key:
                by_title[rel.canonical_title_key].add(aid)
    return {k: len(v) for k, v in by_title.items()}


def evaluate_pair(
    a: ArtistRecord,
    b: ArtistRecord,
    ctx: DetectionContext,
    title_artist_counts: dict[str, int],
) -> PairEvaluation:
    """Evaluate two active Artists using strict precedence rules (ADR-0007, ADR-0063)."""
    pair_key = (min(a.id, b.id), max(a.id, b.id))
    signals: list[str] = []

    # Release overlap metrics
    a_rels = ctx.releases_by_artist.get(a.id, [])
    b_rels = ctx.releases_by_artist.get(b.id, [])
    a_by_ckey: dict[str, list[ReleaseRecord]] = defaultdict(list)
    for r in a_rels:
        if r.canonical_title_key:
            a_by_ckey[r.canonical_title_key].append(r)

    shared_keys: set[str] = set()
    shared_rare_keys: set[str] = set()
    shared_same_year_keys: set[str] = set()
    shared_titles: list[str] = []
    all_shared_are_split_or_soundtrack = True
    idf_sum = 0.0
    total_artists = max(len(ctx.artists), 1)

    for r2 in b_rels:
        ckey = r2.canonical_title_key
        if not ckey or ckey not in a_by_ckey:
            continue
        if ckey not in shared_keys:
            shared_keys.add(ckey)
            shared_titles.append(r2.title)
            df = title_artist_counts.get(ckey, 1)
            idf_sum += math.log((total_artists + 1) / (df + 1))
            if df < GENERIC_RELEASE_THRESHOLD:
                shared_rare_keys.add(ckey)
        for r1 in a_by_ckey[ckey]:
            if r1.original_year is not None and r1.original_year == r2.original_year:
                shared_same_year_keys.add(ckey)
            is_split_or_ost = (
                r1.classification == "soundtrack"
                or r2.classification == "soundtrack"
                or bool(_SPLIT_TITLE_RE.search(r1.title))
                or bool(_SPLIT_TITLE_RE.search(r2.title))
            )
            if not is_split_or_ost:
                all_shared_are_split_or_soundtrack = False

    shared_rel_cnt = len(shared_keys)
    shared_rare_cnt = len(shared_rare_keys)
    shared_same_year_cnt = len(shared_same_year_keys)
    shared_tracks = ctx.shared_track_counts.get(pair_key, 0)
    sample_titles = tuple(sorted(set(shared_titles))[:5])

    # Name comparison signals
    a_soft = normalize_unicode_soft_key(a.display_name)
    b_soft = normalize_unicode_soft_key(b.display_name)
    a_fold = fold_diacritics(a_soft)
    b_fold = fold_diacritics(b_soft)
    a_nothe = strip_leading_the(a_fold)
    b_nothe = strip_leading_the(b_fold)

    a_base, a_disambig = strip_trailing_disambiguation(a.display_name)
    b_base, b_disambig = strip_trailing_disambiguation(b.display_name)
    a_base_fold = fold_diacritics(normalize_unicode_soft_key(a_base))
    b_base_fold = fold_diacritics(normalize_unicode_soft_key(b_base))

    a_inv = comma_invert(a.display_name)
    b_inv = comma_invert(b.display_name)
    exact_comma_inv = (
        (a_inv is not None and fold_diacritics(normalize_unicode_soft_key(a_inv)) == b_fold)
        or (b_inv is not None and fold_diacritics(normalize_unicode_soft_key(b_inv)) == a_fold)
    )

    exact_soft_no_diacritic_change = bool(a_soft) and a_soft == b_soft
    diacritic_only_match = (
        not exact_soft_no_diacritic_change and bool(a_fold) and a_fold == b_fold
    )
    leading_the_only = (
        not exact_soft_no_diacritic_change
        and not diacritic_only_match
        and bool(a_nothe)
        and a_nothe == b_nothe
        and a_fold != b_fold
    )
    disambig_match = (
        (a_disambig is not None or b_disambig is not None)
        and bool(a_base_fold)
        and a_base_fold == b_base_fold
        and a_fold != b_fold
    )
    token_reorder_match = (
        not exact_soft_no_diacritic_change
        and not exact_comma_inv
        and len(a_fold.split()) >= 2
        and sorted_tokens_key(a_fold) == sorted_tokens_key(b_fold)
    )

    # Compound formatting variant (same set of >=2 participants, e.g. "A & B" vs "A X B").
    parts_a = {fold_diacritics(p) for p in split_compound_participants(a.display_name)}
    parts_b = {fold_diacritics(p) for p in split_compound_participants(b.display_name)}
    compound_format_variant = len(parts_a) >= 2 and parts_a == parts_b and a_fold != b_fold

    lev_d, lev_ratio, via_inv = best_edit_distance(a.display_name, b.display_name, max_dist=3)
    lev_dist_out = lev_d if lev_d <= 3 else None

    if exact_soft_no_diacritic_change:
        signals.append("unicode_soft_key_exact")
    if diacritic_only_match:
        signals.append("diacritic_folded")
    if exact_comma_inv:
        signals.append("comma_inverted")
    if leading_the_only:
        signals.append("leading_the_diff")
    if disambig_match:
        signals.append("disambiguation_parenthetical")
    if token_reorder_match:
        signals.append("token_reordered")
    if compound_format_variant:
        signals.append("compound_format_variant")
    if lev_dist_out is not None and lev_dist_out > 0:
        signals.append(f"damerau_lev_{lev_dist_out}{'_inv' if via_inv else ''}")
    if shared_rare_cnt > 0:
        signals.append(f"shared_rare_releases:{shared_rare_cnt}")
    elif shared_rel_cnt > 0:
        signals.append(f"shared_generic_releases:{shared_rel_cnt}")
    if shared_same_year_cnt > 0:
        signals.append(f"same_year:{shared_same_year_cnt}")
    if shared_tracks > 0:
        signals.append(f"shared_tracks:{shared_tracks}")

    # =========================================================================
    # HARD PRECEDENCE OVERRIDES (ALWAYS evaluated before positive merge tiers!)
    # =========================================================================

    # Override 1: Conflicting accepted external identifiers.
    ext_conflict = has_conflicting_external_ids(a.id, b.id, ctx.external_ids_by_artist)
    if ext_conflict:
        signals.append("conflicting_external_id")
        return PairEvaluation(
            artist_a_id=pair_key[0],
            artist_b_id=pair_key[1],
            tier=TIER_DISTINCT,
            default_action=ACTION_SKIP,
            cannot_merge=True,
            signals=tuple(signals),
            lev_dist=lev_dist_out,
            lev_ratio=lev_ratio,
            shared_releases=shared_rel_cnt,
            shared_same_year=shared_same_year_cnt,
            shared_tracks=shared_tracks,
            sample_shared_titles=sample_titles,
            ext_id_conflict=True,
            notes="Conflicting accepted external identifiers prevent automatic merge.",
        )

    # Override 2: Verified artist_relationship (Phase 2+).
    if pair_key in ctx.verified_relationships:
        signals.append("verified_artist_relationship")
        return PairEvaluation(
            artist_a_id=pair_key[0],
            artist_b_id=pair_key[1],
            tier=TIER_RELATED,
            default_action=ACTION_KEEP_SEPARATE,
            cannot_merge=True,
            signals=tuple(signals),
            lev_dist=lev_dist_out,
            lev_ratio=lev_ratio,
            shared_releases=shared_rel_cnt,
            shared_same_year=shared_same_year_cnt,
            shared_tracks=shared_tracks,
            sample_shared_titles=sample_titles,
            ext_id_conflict=False,
            notes="Protected by verified Artist Relationship (ADR-0063).",
        )

    # Override 3: Distinct musical entity (backing band / project / compound participant).
    # Release overlap NEVER overrides an established entity distinction.
    distinction = classify_entity_distinction(a, b)
    if distinction is not None:
        d_kind, rel_type, src_id, tgt_id, reason = distinction
        signals.append(d_kind)
        is_compound_credit = (
            d_kind == "compound_participant"
            or bool(_FEATURED_MARKER_RE.search(a.display_name))
            or bool(_FEATURED_MARKER_RE.search(b.display_name))
        )
        return PairEvaluation(
            artist_a_id=pair_key[0],
            artist_b_id=pair_key[1],
            tier=TIER_RELATED,
            default_action=ACTION_KEEP_SEPARATE,
            cannot_merge=True,
            signals=tuple(signals),
            lev_dist=lev_dist_out,
            lev_ratio=lev_ratio,
            shared_releases=shared_rel_cnt,
            shared_same_year=shared_same_year_cnt,
            shared_tracks=shared_tracks,
            sample_shared_titles=sample_titles,
            ext_id_conflict=False,
            proposed_relationship_type=rel_type,
            relationship_source_id=src_id,
            relationship_target_id=tgt_id,
            is_compound_credit_candidate=is_compound_credit,
            notes=reason,
        )

    # Override 4: Split-album / soundtrack-only / generic-title-only overlap with low name sim.
    if shared_rel_cnt > 0 and all_shared_are_split_or_soundtrack and lev_ratio < 0.75:
        signals.append("split_or_soundtrack_only")
        return PairEvaluation(
            artist_a_id=pair_key[0],
            artist_b_id=pair_key[1],
            tier=TIER_DISTINCT,
            default_action=ACTION_SKIP,
            cannot_merge=True,
            signals=tuple(signals),
            lev_dist=lev_dist_out,
            lev_ratio=lev_ratio,
            shared_releases=shared_rel_cnt,
            shared_same_year=shared_same_year_cnt,
            shared_tracks=shared_tracks,
            sample_shared_titles=sample_titles,
            ext_id_conflict=False,
            notes="Shared releases are split albums or soundtracks; distinct Artists.",
        )

    # =========================================================================
    # POSITIVE IDENTITY-EQUIVALENCE TIERS (Evidence only; never proof!)
    # =========================================================================
    min_len = min(len(a_fold), len(b_fold))
    risk_flags: list[str] = []
    both_own_releases_no_overlap = (
        a.release_count > 0 and b.release_count > 0 and shared_rel_cnt == 0
    )
    if both_own_releases_no_overlap:
        risk_flags.append("both_own_releases_no_overlap")
    if min_len < MIN_UNSHARED_TIER1_LEN and shared_rel_cnt == 0:
        risk_flags.append("short_name_no_shared_release")
    punct_a = set(_IDENTITY_PUNCT_RE.findall(a.display_name))
    punct_b = set(_IDENTITY_PUNCT_RE.findall(b.display_name))
    identity_punct_diff = punct_a != punct_b
    if identity_punct_diff and shared_rel_cnt == 0:
        risk_flags.append("identity_punctuation_diff_no_overlap")
    if disambig_match and shared_rel_cnt == 0:
        risk_flags.append("geo_or_disambig_no_overlap")

    # Compound formatting variation (e.g. "Busta Rhymes & J Dilla" vs "Busta Rhymes X J Dilla"):
    # Always route to REVIEW rather than auto-MERGE.
    if compound_format_variant:
        risk_flags.append("compound_billing_variant")
        return PairEvaluation(
            artist_a_id=pair_key[0],
            artist_b_id=pair_key[1],
            tier=TIER_REVIEW,
            default_action=ACTION_REVIEW,
            cannot_merge=False,
            signals=tuple(signals),
            lev_dist=lev_dist_out,
            lev_ratio=lev_ratio,
            shared_releases=shared_rel_cnt,
            shared_same_year=shared_same_year_cnt,
            shared_tracks=shared_tracks,
            sample_shared_titles=sample_titles,
            ext_id_conflict=False,
            risk_flags=tuple(risk_flags),
            review_priority="standard_review",
            notes="Formatting variation of identical compound billing; verify before merging.",
        )

    # Guardrail: demote insufficiently supported high-risk pairs to tier2_review:
    # - Short names (<6 chars) with 0 shared releases (e.g. Free!!/Free, God/God?, Frost*/Frost, TM/TM (PT))
    # - Identity-bearing punctuation diff (?, !, *, $, ') when BOTH artists own releases with 0 overlap
    #   (e.g. Therapy/Therapy?, Harm's Way/Harms Way, Frost*/Frost)
    blocked_from_tier1 = (
        (min_len < MIN_UNSHARED_TIER1_LEN and shared_rel_cnt == 0)
        or (identity_punct_diff and both_own_releases_no_overlap)
        or (disambig_match and shared_rel_cnt == 0)
    )

    # Tier 1 (High-confidence duplicate recommendation):
    is_tier1 = (not blocked_from_tier1) and (
        (exact_soft_no_diacritic_change and min_len >= 3)
        or (exact_comma_inv and min_len >= 4)
        or (
            lev_dist_out is not None
            and lev_dist_out <= 2
            and lev_ratio >= 0.80
            and min_len >= 5
            and shared_rare_cnt >= 1
            and not all_shared_are_split_or_soundtrack
        )
        or (
            leading_the_only
            and shared_rare_cnt >= 1
            and not all_shared_are_split_or_soundtrack
        )
        or (
            disambig_match
            and shared_rare_cnt >= 1
            and not all_shared_are_split_or_soundtrack
        )
        or (
            diacritic_only_match
            and shared_rare_cnt >= 1
            and not all_shared_are_split_or_soundtrack
        )
        or (
            token_reorder_match
            and shared_rare_cnt >= 1
            and not all_shared_are_split_or_soundtrack
        )
    )
    if is_tier1:
        return PairEvaluation(
            artist_a_id=pair_key[0],
            artist_b_id=pair_key[1],
            tier=TIER_HIGH,
            default_action=ACTION_MERGE,
            cannot_merge=False,
            signals=tuple(signals),
            lev_dist=lev_dist_out,
            lev_ratio=lev_ratio,
            shared_releases=shared_rel_cnt,
            shared_same_year=shared_same_year_cnt,
            shared_tracks=shared_tracks,
            sample_shared_titles=sample_titles,
            ext_id_conflict=False,
            risk_flags=tuple(risk_flags),
            review_priority="tier1_candidate",
            notes="High-confidence identity-equivalence candidate (review required before apply).",
        )

    # Tier 2 (Review required):
    is_tier2 = (
        exact_soft_no_diacritic_change
        or diacritic_only_match
        or leading_the_only
        or disambig_match
        or token_reorder_match
        or (lev_dist_out is not None and lev_dist_out <= 2 and lev_ratio >= 0.82 and min_len >= 6)
        or (
            shared_rare_cnt >= 1
            and shared_same_year_cnt >= 1
            and shared_tracks >= 3
            and not all_shared_are_split_or_soundtrack
        )
    )
    if is_tier2:
        max_rel = max(a.release_count, b.release_count)
        if (
            (leading_the_only and max_rel >= 8 and min_len >= 6)
            or (shared_rare_cnt >= 1 and shared_same_year_cnt >= 1 and shared_tracks >= 3)
            or (lev_dist_out == 1 and lev_ratio >= 0.88 and max_rel >= 5)
            or (diacritic_only_match and max_rel >= 5)
        ):
            priority = "high_priority_review"
        elif max_rel >= 1:
            priority = "standard_review"
        else:
            priority = "low_priority_review"

        note = "Review required: verify identity equivalence before merging."
        if blocked_from_tier1:
            note = f"Demoted from tier1_high for safety ({', '.join(risk_flags)}); verify before merging."
        elif lev_ratio < 0.40 and shared_tracks >= 3:
            note = (
                "Possible historical name change or misattributed release "
                "(rare same-year release + shared track titles; verify carefully)."
            )
        return PairEvaluation(
            artist_a_id=pair_key[0],
            artist_b_id=pair_key[1],
            tier=TIER_REVIEW,
            default_action=ACTION_REVIEW,
            cannot_merge=False,
            signals=tuple(signals),
            lev_dist=lev_dist_out,
            lev_ratio=lev_ratio,
            shared_releases=shared_rel_cnt,
            shared_same_year=shared_same_year_cnt,
            shared_tracks=shared_tracks,
            sample_shared_titles=sample_titles,
            ext_id_conflict=False,
            risk_flags=tuple(risk_flags),
            review_priority=priority,
            notes=note,
        )

    # Default: distinct / insufficient evidence.
    return PairEvaluation(
        artist_a_id=pair_key[0],
        artist_b_id=pair_key[1],
        tier=TIER_DISTINCT,
        default_action=ACTION_SKIP,
        cannot_merge=False,
        signals=tuple(signals),
        lev_dist=lev_dist_out,
        lev_ratio=lev_ratio,
        shared_releases=shared_rel_cnt,
        shared_same_year=shared_same_year_cnt,
        shared_tracks=shared_tracks,
        sample_shared_titles=sample_titles,
        ext_id_conflict=False,
        notes="Insufficient identity-equivalence evidence; retain separate.",
    )


def choose_winner(members: list[ArtistRecord]) -> ArtistRecord:
    """Select the recommended surviving canonical Artist from a duplicate cluster."""

    def rank_key(a: ArtistRecord) -> tuple[int, int, int, int, int, int, int, int, int]:
        _, has_disambig = strip_trailing_disambiguation(a.display_name)
        return (
            1 if a.is_system else 0,
            1 if a.field_lock_count > 0 else 0,
            1 if a.external_id_count > 0 else 0,
            1 if a.release_count > 0 else 0,
            0 if comma_invert(a.display_name) is not None else 1,
            0 if has_hex_escape(a.display_name) else 1,
            0 if has_disambig is not None else 1,
            a.release_count,
            a.track_credit_count,
        )

    # Sort descending by rank_key, tie-breaking by lowest id (earliest ingested).
    return max(members, key=lambda a: (rank_key(a), -a.id))


def propose_canonical_display_name(
    winner: ArtistRecord, members: list[ArtistRecord]
) -> tuple[str, bool, str, str]:
    """Propose the preferred canonical display name separately from the surviving Artist ID.

    Returns `(proposed_name, rename_required, confidence, evidence)`.
    """
    candidates = [m for m in members if not m.is_system]
    if not candidates:
        return winner.display_name, False, "high", "survivor_default"

    def is_malformed(name: str) -> bool:
        return (
            name.startswith(".")
            or "\ufffd" in name
            or has_hex_escape(name)
            or comma_invert(name) is not None
            or strip_trailing_disambiguation(name)[1] is not None
        )

    def has_diacritics(name: str) -> bool:
        return fold_diacritics(name) != name

    def has_meaningful_styling(name: str) -> bool:
        return bool(re.search(r"[-'$*]|(?:[A-Z]\.){2,}", name)) and not is_malformed(name)

    def style_score(m: ArtistRecord) -> tuple[int, int, int, int, int, int]:
        name = m.display_name
        return (
            1 if m.field_lock_count > 0 else 0,
            0 if is_malformed(name) else 1,
            1 if has_diacritics(name) and not is_malformed(name) else 0,
            1 if has_meaningful_styling(name) else 0,
            1 if name != name.lower() and name != name.upper() else 0,
            m.release_count,
        )

    best = max(candidates, key=lambda m: (style_score(m), -m.id))
    if best.display_name == winner.display_name:
        return winner.display_name, False, "high", "survivor_name_clean"

    reasons: list[str] = []
    if is_malformed(winner.display_name) and not is_malformed(best.display_name):
        reasons.append("survivor_name_malformed")
    if has_diacritics(best.display_name) and not has_diacritics(winner.display_name):
        reasons.append("preserves_diacritics")
    if has_meaningful_styling(best.display_name) and not has_meaningful_styling(winner.display_name):
        reasons.append("preserves_punctuation_or_styling")
    if best.field_lock_count > 0:
        reasons.append("field_locked_name")
    if not reasons:
        return winner.display_name, False, "high", "survivor_default"

    conf = "high" if ("survivor_name_malformed" in reasons or "field_locked_name" in reasons) else "medium"
    return best.display_name, True, conf, ";".join(reasons)


def check_alias_eligibility(
    winner: ArtistRecord,
    loser: ArtistRecord,
    tier: str,
    ctx: DetectionContext,
) -> tuple[bool, str]:
    """Determine whether creating an ingestion alias for `loser` on `winner` is safe.

    Returns (add_alias, conflict_note).
    """
    if tier not in (TIER_HIGH, TIER_REVIEW):
        return False, "tier_not_eligible"
    if len(loser.name_key) < MIN_ALIAS_KEY_LEN:
        return False, "short_ambiguous_name"
    if is_compound_billing(loser.display_name):
        return False, "compound_billing"
    if loser.name_key == winner.name_key:
        return False, "same_name_key"

    # Check alias conflict in `ingestion` scope.
    existing_owners = ctx.aliases_by_key_scope.get((loser.name_key, "ingestion"), set())
    other_owners = existing_owners - {winner.id, loser.id}
    if other_owners:
        return False, f"alias_conflict_owners:{sorted(other_owners)}"

    # Check if another distinct active Artist already owns this exact name_key.
    for aid, art in ctx.artists.items():
        if aid not in (winner.id, loser.id) and art.name_key == loser.name_key:
            return False, f"live_artist_name_conflict:{aid}"

    return (tier == TIER_HIGH), ""


def build_constrained_clusters(
    ctx: DetectionContext,
    evaluations: list[PairEvaluation],
) -> tuple[list[list[int]], list[PairEvaluation]]:
    """Cluster ONLY `tier1_high` edges via Union-Find with strict transitive-merge protection.

    Any edge that would transitively unite two Artists connected by a `cannot_merge`
    constraint OR by `classify_entity_distinction` OR by conflicting external IDs is
    blocked and returned in `blocked_edges` as `tier2_review`.
    """
    cannot_merge: set[tuple[int, int]] = set(ctx.verified_relationships)
    tier1_edges: list[PairEvaluation] = []
    for ev in evaluations:
        pk = (min(ev.artist_a_id, ev.artist_b_id), max(ev.artist_a_id, ev.artist_b_id))
        if ev.cannot_merge:
            cannot_merge.add(pk)
        elif ev.tier == TIER_HIGH:
            tier1_edges.append(ev)

    # Sort deterministically so clustering is reproducible.
    tier1_edges.sort(key=lambda e: (-e.shared_releases, -e.lev_ratio, e.artist_a_id, e.artist_b_id))

    parent: dict[int, int] = {}
    members: dict[int, set[int]] = {}

    def find(x: int) -> int:
        if x not in parent:
            parent[x] = x
            members[x] = {x}
        while parent[x] != x:
            parent[x] = parent[parent[x]]
            x = parent[x]
        return x

    def components_compatible(root_a: int, root_b: int) -> str | None:
        for u in members[root_a]:
            for v in members[root_b]:
                pk = (min(u, v), max(u, v))
                if pk in cannot_merge:
                    return f"cannot_merge_pair:{u}:{v}"
                art_u = ctx.artists[u]
                art_v = ctx.artists[v]
                if art_u.is_system or art_v.is_system:
                    return f"system_artist:{u}:{v}"
                if has_conflicting_external_ids(u, v, ctx.external_ids_by_artist):
                    return f"conflicting_external_id:{u}:{v}"
                if classify_entity_distinction(art_u, art_v) is not None:
                    return f"entity_distinction:{u}:{v}"
        return None

    blocked_edges: list[PairEvaluation] = []
    for ev in tier1_edges:
        ra = find(ev.artist_a_id)
        rb = find(ev.artist_b_id)
        if ra == rb:
            continue
        blocker = components_compatible(ra, rb)
        if blocker is not None:
            blocked_edges.append(
                PairEvaluation(
                    artist_a_id=ev.artist_a_id,
                    artist_b_id=ev.artist_b_id,
                    tier=TIER_REVIEW,
                    default_action=ACTION_REVIEW,
                    cannot_merge=True,
                    signals=ev.signals + ("blocked_by_transitive_guard",),
                    lev_dist=ev.lev_dist,
                    lev_ratio=ev.lev_ratio,
                    shared_releases=ev.shared_releases,
                    shared_same_year=ev.shared_same_year,
                    shared_tracks=ev.shared_tracks,
                    sample_shared_titles=ev.sample_shared_titles,
                    ext_id_conflict=ev.ext_id_conflict,
                    notes=f"Blocked transitive cluster merge ({blocker}).",
                )
            )
            continue
        if len(members[ra]) < len(members[rb]):
            ra, rb = rb, ra
        parent[rb] = ra
        members[ra].update(members[rb])
        del members[rb]

    clusters = [sorted(m) for m in members.values() if len(m) > 1]
    clusters.sort(key=lambda c: (-len(c), c[0]))
    return clusters, blocked_edges


def validate_merge_set_constraints(
    merge_pairs: list[tuple[int, int]],
    ctx: DetectionContext,
) -> list[str]:
    """Independently validate a complete set of `(loser_id, winner_id)` merge pairs.

    Used by `merge-duplicate-artists.py` to enforce all identity-distinction,
    cannot-merge, system-artist, cycle, and full-cluster transitive constraints
    regardless of how the CSV plan was edited.
    """
    errors: list[str] = []
    losers_by_winner: dict[int, list[int]] = defaultdict(list)
    seen_losers: set[int] = set()
    all_winners: set[int] = set()

    for loser_id, winner_id in merge_pairs:
        if loser_id == winner_id:
            errors.append(f"Self-merge rejected: artist {loser_id}")
            continue
        if loser_id in seen_losers:
            errors.append(f"Duplicate loser_id {loser_id} in merge plan")
            continue
        seen_losers.add(loser_id)
        all_winners.add(winner_id)
        losers_by_winner[winner_id].append(loser_id)

        if loser_id not in ctx.artists:
            errors.append(f"Loser artist {loser_id} not found or already retired")
            continue
        if winner_id not in ctx.artists:
            errors.append(f"Winner artist {winner_id} not found or already retired")
            continue

        loser = ctx.artists[loser_id]
        winner = ctx.artists[winner_id]
        if loser.is_system or winner.is_system:
            errors.append(
                f"Protected system artist cannot be merged: {loser.display_name} -> {winner.display_name}"
            )

    # Reject merge chains / cycles within the same plan (a winner cannot also be a loser).
    chained = seen_losers & all_winners
    if chained:
        errors.append(f"Chained/cyclic merge targets in plan: {sorted(chained)}")

    # Full-cluster pairwise validation for every survivor group.
    for winner_id, loser_ids in losers_by_winner.items():
        if winner_id not in ctx.artists:
            continue
        group_ids = [winner_id] + [lid for lid in loser_ids if lid in ctx.artists]
        for idx, u_id in enumerate(group_ids):
            for v_id in group_ids[idx + 1 :]:
                pk = (min(u_id, v_id), max(u_id, v_id))
                u = ctx.artists[u_id]
                v = ctx.artists[v_id]
                if pk in ctx.verified_relationships:
                    errors.append(
                        f"Blocked by verified Artist Relationship: "
                        f"'{u.display_name}' ({u_id}) <-> '{v.display_name}' ({v_id})"
                    )
                if has_conflicting_external_ids(u_id, v_id, ctx.external_ids_by_artist):
                    errors.append(
                        f"Blocked by conflicting external identifiers: "
                        f"'{u.display_name}' ({u_id}) <-> '{v.display_name}' ({v_id})"
                    )
                distinction = classify_entity_distinction(u, v)
                if distinction is not None:
                    errors.append(
                        f"Blocked by entity-distinction guard ({distinction[1]}): "
                        f"'{u.display_name}' ({u_id}) <-> '{v.display_name}' ({v_id}) — {distinction[4]}"
                    )

    return errors


def compute_plan_sha256(path: Path) -> str:
    """Compute canonical SHA-256 hex digest of a plan file for approval binding."""
    return hashlib.sha256(path.read_bytes()).hexdigest()
