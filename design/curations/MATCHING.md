# Reference identity and collection tracking

## Three separate questions

**What did the source say?** Keep immutable edition evidence and the ordinal printed by the publisher. **Which album does it mean?** Link to a durable reference identity even if nothing is owned. **What in this library satisfies it?** Link the reference to a qualifying canonical Release when available. Each layer can be corrected without changing the other layers' source facts.

A clean and sufficiently identified album with no catalog candidate can be Missing. A malformed entry, vague title or unresolved conflict belongs in review. Avoid creating phantom playable Artists, Releases or Tracks. A reference must survive catalog deletion.

## Resolution sequence

1. Parse the source credit, title, disambiguation, original year, edition year, release type and external IDs separately. Preserve raw text, accents, script, punctuation and source line. Use existing normalization for candidate search. Preserve live, remix, re-recording, soundtrack, compilation and disambiguating language.
2. Resolve approved reference decisions and redirects first. Invalidate a stale target and request review if it disappears or strong identifiers conflict. Never silently undo an operator's rejection.
3. Look for a consistent verified release-group identifier, then verified edition-to-group mapping. Distinguish MusicBrainz Artist, Release and Release Group identifiers. Optional local mirror enrichment can help. Core matching works offline.
4. Evaluate independent Artist identity, canonical title, year and kind with the existing edition-folding rules. Proposed conservative automatic link requires a single compatible strong ID or one uniquely corroborated canonical match with confirmed Artist, exact normalized canonical title, compatible type and original year. Conflicting identifiers or multiple viable results require review even with a high text score.
5. Unambiguous `artist_alias` and `release_alias` matches participate in automatic reference matching when a single non-retired Artist and single non-retired Release match (requiring matching `original_year` when provided, and permitting a single unique Release match when `original_year` is omitted); ambiguous or uncorroborated aliases, multiple matching Releases, and `artist_relationship` links aid candidate discovery only. Never treat a membership of a band as an alias. Fuzzy text, multiple year-less matches, and edition ambiguity require review. Persist reasons, candidates, rule version and decision provenance. Confidence labels describe evidence, not uncalibrated probabilities.
6. Resolve against other references before creating one. An operator can confirm a specific identity without a year, or mark a reference as verified missing. Recheck newly acquired catalog evidence separately. Use transactional uniqueness for verified IDs and serialized candidate creation to avoid races. Do not impose global uniqueness on artist/title/year alone.

Example: a source printing “White Album” and one printing “The Beatles” can be mapped to the same verified reference. A remaster's edition year can coexist with the 1968 original year. Keep the publisher's year visible on inspection even if the displayed reference year is corrected. A different recording sharing a title needs its own reference.

## Review and correction

Show side-by-side source, candidate identities, evidence and prior negative decisions. **Core (`CUR-04`)** actions include confirm existing reference, create distinct reference, link or unlink catalog match, reject candidate, mark unresolved, **merge references** (with acyclic redirects), reassign and undo; combined multi-album rows are flagged for review or exclusion. **Extended (`CUR-15`)** adds 1-to-many combined-entry subposition splitting and post-merge **reference split**. Every write carries a revision and actor. Preview counts, score and preference consequences. A stale decision fails without partial changes.

On merge retain redirects and source history, count overlapping memberships only once, and flag conflicting preferences for resolution. On Extended split explicitly allocate memberships, links and preference decisions to each successor. Prevent cycles. Recalculate impacted scores and ownership. Historical reports preserve their recorded facts. These operations never merge canonical media on the operator's behalf.

## Collection status

| Visible state | Rule | Counts toward actual completion? |
|---|---|---|
| In library | Confirmed qualifying active Release with playable content and no known shortfall or blocking issue | Yes |
| Partial | Confirmed Release with known missing required memberships or an evidenced partial import | No |
| Missing | Resolved reference with no qualifying catalog Release and no pending ambiguity | No |
| Unavailable | Linked Release with no playable content, quarantine or confirmed storage outage | No |
| Unresolved | Insufficient evidence to identify the album or decide ownership | No |
| Ambiguous | Competing matches or contradictory identifiers | No |

Tie `Partial` directly to existing Release completeness observations (`ADR-0053` `source_observation` track-count shortfalls) and review-linked Track deletion incompleteness (`ADR-0072`) rather than inventing a parallel completeness heuristic. An open review alone may require inspection. Do not assume a missing Track count when no expected Track count exists. Proposed default allows a playable qualified Release with unknown Track completeness, labeled “Completeness unverified”. Offer strict verification as a policy. A transient storage check failure retains the last good observation with a stale indicator until confirmed. Keep Partial, Unavailable and unresolved separate from the default Missing export.

**Qualification defaults for review.** Accept the existing canonical studio Release across qualifying remasters or deluxe editions unless a Curation explicitly names a different edition. A Virtual Release qualifies only if it accurately represents the required album with complete playable membership under policy. Do not assume a scattered set of Tracks fulfills a compilation. Keep explicitly identified live Releases separate. Allow instance defaults and scoped overrides for compilations, live albums, soundtracks, box sets, various artists, Virtual Releases, editions and completeness. Preview the impact on tracking before saving. Aggregate cross-list needs by reference and expose the remaining unmet edition requirements.

## Preference and arithmetic

- Shared preference is neutral, Wanted or Ignored. Wanted applies to a distinct reference and can be fulfilled only when all applicable active requirements qualify. Record acquisition time, clear active Wanted, keep history and offer to restore it if subsequently lost. Do not silently re-add Wanted.
- Ignored hides the reference from default acquisition queues. Preserve original membership, true missing counts and Acclaim. Separate explicit Ignore from policy exclusions. Provide Include ignored and Include excluded controls. A hidden gap count and reason must be visible.
- Within a Curation each distinct eligible target counts once. Include unresolved source items once each until resolved. In Core, a combined entry naming multiple albums is flagged in review (resolving to one primary reference or excluded with a reason); in Extended (`CUR-15`), splitting a combined entry preserves its displayed parent rank and exposes each confirmed album as a separate collection target. Exclude editorial notes, confirmed duplicate appearances and explicitly out-of-scope items with a reason. Show both source positions and target count when different.
- Actual completion = available targets / all collection targets. Adjusted completion = available eligible targets / all eligible targets, excluding ignored and policy-excluded targets from both terms. For 87 available and ten ignored missing of 100, show 87/100 = 87% and 87/90 = 96.7%. Zero denominator displays “No eligible releases”. Never round an incomplete fraction up to a completed badge.
- Across Curations count distinct references for unique library totals. A reference missing in only one of three scoped requirements appears once with missing count 1 and total appearances 3. Report unresolved targets separately. When a reference has mixed states use an explicit mixed breakdown. Never infer unique totals by summing Curation sizes.

## Automatic updates

React after committed ingest, re-drop, Track correction, retirement, catalog merge, split, deletion, availability confirmation, review closure, reference correction and policy change. Re-evaluate only affected targets, retain declined candidates and avoid querying external providers on every event. Repair stale links through scheduled reconciliation. Rank and Acclaim must remain unchanged after an ownership-only event. See [Technical specification](SPEC.md) for convergence and [Acceptance](ACCEPTANCE.md) for proof.
