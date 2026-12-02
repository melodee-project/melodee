# Canonical music identity regression map

This maps the required CMA regressions to executable tests. It is not a new
qualification claim: all listed tests run in the full gate against disposable
fixtures.

| Invariant | Evidence |
|---|---|
| Featured artists and billing preservation | `tests/ingest.rs::featured_billing_creates_distinct_artists_and_preserves_the_billing`; `tests/database.rs` credit uniqueness |
| Artist aliases are scoped evidence, not global names | `tests/database.rs::aliases_are_scoped_and_duplicates_are_rejected`; `scoped_aliases_resolve_ingestion_names_and_report_ambiguity` |
| Multiple editions/reissues; original year | `tests/ingest.rs::original_reissue_delta_and_virtual_release_are_canonical_and_idempotent` (reissue resolves the canonical Release, preserves the original year, reuses Tracks, accepts additions) |
| Deluxe/additional tracks | Same test’s two studio additions; additions create Tracks/memberships without replacing the original edition |
| Compilation reconciliation | `tests/database.rs::compilation_release_uses_reserved_various_artists` (and virtual Release membership assertions); compilation/Virtual Releases reuse shared Tracks |
| Virtual Release membership | `tests/ingest.rs` flagship test: five shared Tracks plus two exclusives, reserved Various Artists identity, no per-membership audio copy |
| Canonical Track identity | flagship test plus `same_title_with_a_different_performance_artist_is_a_new_track`; identical bytes reuse the Track/asset |
| Exceptional live recordings | `live_material_is_labelled_and_kept_distinct_from_the_studio_track`: a Live-classified Release gets the approved uppercase `(LIVE)` title, producing a distinct Track from the same-title studio recording; also `same_title_with_a_different_performance_artist_is_a_new_track` |
| Various Artists | `tests/database.rs::compilation_release_uses_reserved_various_artists`; `tests/ingest.rs` Virtual Release main Artist |
| Conflicting/incomplete metadata | `required_field_failure_is_retained_for_review_without_fabrication`; `contradictory_sidecar_evidence_is_reviewed_not_guessed` |
| Unicode, punctuation, apostrophes | `tests/database.rs::unicode_and_quoted_titles_round_trip_through_bound_parameters`; metadata DecentDB Unicode fixture |
| Concurrent identity convergence | `tests/ingest.rs::concurrent_imports_converge_on_one_identity` |
| Concurrent Track assessment convergence | `parallel_original_and_reissue_converge_on_one_canonical_release`; quality retire+insert is serialized by Track identity, so concurrent ingestion cannot create two current assessments |
| Ingestion-order convergence | `reversed_original_reissue_order_preserves_the_earliest_original_year`: reissue-first then original resolves the same Release and corrects the original year to the earliest observed year |
| Duplicate/reimport idempotency | flagship test reimport/effects assertions |

## Boundaries

- Live-classified source Tracks are labelled `(LIVE)` before identity resolution, so a same-title studio and live performance are distinct canonical Tracks.
- Release identity is title + main Artist + Release kind; a later edition with the
  same scope resolves to the canonical Release and does not overwrite its original
  year. Classification is presentation, not a separate release-identity key.
- The tests prove the synthetic pipeline behavior and database constraints; they
  do not prove a real corpus, external provider accuracy or client behavior.
- Track merge/split and manual review are API/database tested, but real dataset
  reconciliation remains qualification work (S2-01/S6).


Seeded permutations 7/19/42 over Track ordering converge on identical membership; reversed and parallel edition tests cover canonical release/year convergence.
