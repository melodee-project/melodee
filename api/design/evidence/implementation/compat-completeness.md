# Compatibility completeness and search-index evidence (DATA-18/19/20)

Date: 2026-12-01. Scope: `api/src/compat/{subsonic,jellyfin}.rs`, the
compatibility suites in `api/tests/api_v1.rs`, and disposable PostgreSQL plan
measurements. No contract, schema or OpenAPI change.

## DATA-18 — remove capped listings and in-memory identity lookup

Changes:

- Jellyfin `item_by_id` no longer loads `LIMIT 500` album/artist lists and scans
  them in memory. It performs direct canonical `public_id` lookups for Track,
  Release and Artist, each with the retirement rule applied (`retired_at IS
  NULL`, and `kind <> 'system'` for Artists). One query per identity kind,
  independent of alphabetical rank.
- OpenSubsonic `getArtists` no longer has the hard `LIMIT 2000`; it enumerates
  every non-retired, non-system Artist once, ordered by `name_key, id`, and keeps
  the protocol index grouping.
- `getIndexes` is implemented with the same complete enumeration and index
  metadata (`ignoredArticles`, `lastModified`, `shortcut`).
- `getArtist` and `getAlbum` no longer truncate their album/song lists at 500
  rows; the lists are complete and deterministically ordered.
- `search3` excludes retired/system identities consistently with enumeration.

Automated tests (`api/tests/api_v1.rs`):

- `compatibility_artist_enumeration_and_identity_lookup_are_complete`
  - seeds 2,050 additional Artists (> the former 2,000 cap) and 600 Releases for
    the last Artist;
  - asserts `getArtists` and `getIndexes` return exactly the DB-ordered
    non-retired, non-system Artist ids, with no duplicates and matching order;
  - asserts Jellyfin resolves the rank-550 Release and the rank-2,050 Artist by
    id; `getArtist` returns all 600 albums;
  - asserts unknown and retired ids return the protocol misses (`404` for
    Jellyfin, Subsonic error code `70`), and no credential returns `401`.

## DATA-19 — batch Jellyfin playlist detail reads

`playlist_detail` now issues one `t.public_id = ANY($3)` Track query and then
reassembles items from the ordered playlist entries, so repeated Tracks keep
their separate occurrences and missing/retired entries are omitted in place.

Automated test
`jellyfin_playlist_detail_batches_reads_and_preserves_repeated_occurrences`:

- 120-entry playlist over three Tracks in the interleaved pattern
  `[0,1,0,2,1,2]`;
- asserts the returned `Items` are exactly the 120 expected ids in order, that
  repeats are preserved, and that the request consumed fewer than 60 database
  transactions (the former N+1 path needed two statements per entry);
- retires one Track and asserts only its occurrences disappear, with the order of
  the remaining repeated occurrences unchanged.

## DATA-20 — search predicates aligned with normalized-key indexes

The compatibility search predicates now normalize the client term with
`melodee_domain::text::search_key` and match the indexed normalized columns
(`artist.name_key`, `release.title_key`, `track.title_key`) with `LIKE ... ESCAPE
'\'`. `LIKE` metacharacters are escaped after normalization, so `%` and `_` stay
literal and full-width/case variants still match. The display columns are no
longer searched with `ILIKE`.

Correctness regression:
`compatibility_search_normalizes_case_unicode_and_escapes_literals` asserts
uppercase and Unicode queries match their display values, `100%` matches only the
literal-percent rows (not every row), `Under_score` does not act as a wildcard,
and the Jellyfin `searchTerm` path shares the behavior.

### Plan measurements (EXPLAIN ANALYZE, BUFFERS)

Fixture: disposable PostgreSQL 18.3 cluster from `api/scripts/dev-db.sh`;
200,000 Artists, 40,000 Releases, 120,000 Tracks; `ANALYZE` run before each plan.
Terms: common, rare, Unicode and empty, at that staged size.

| Query | Predicate (before/after) | Plan | Execution | Shared buffers |
|---|---|---|---|---|
| Artist common | `display_name ILIKE '%common artist 42%'` (before) | Parallel Seq Scan on `artist` | 51.612 ms | hit=3405 read=7 |
| Artist common | `name_key LIKE '%common artist 42%'` (after) | Bitmap Index Scan on `artist_name_key_trgm` → Bitmap Heap Scan | 1.514 ms | hit=62 read=43 |
| Artist rare | `name_key LIKE '%rare hidden ensemble 1000%'` | Bitmap Index Scan on `artist_name_key_trgm` | 0.765 ms | hit=70 read=21 |
| Artist Unicode | `name_key LIKE '%björk guðmundsdóttir%'` | Bitmap Index Scan on `artist_name_key_trgm` | 0.052 ms | hit=40 |
| Artist empty term | `name_key LIKE '%%'` + `ORDER BY name_key LIMIT 20` | Index Scan on `artist_name_key_lookup` (bounded top-N) | 0.039 ms | hit=6 read=3 |
| Release common | `title_key LIKE '%common release 42%'` + `ORDER BY title_key LIMIT 20` | Index Scan on `release_title_key_lookup`, filter on key | 7.406 ms | hit=7134 |
| Track common | `title_key LIKE '%common track 99999%'` | Bitmap Index Scan on `track_title_key_trgm` → Bitmap Heap Scan | 6.475 ms | hit=428 read=88 |

Notes and limits:

- At 20,000 Artists the planner correctly prefers a cheap sequential scan over
  the trigram GIN index; the index is selected at the 200,000-Artist stage. The
  reported defect was that the predicate could *never* use the index, which is
  fixed.
- The common Release search still walks the ordered `title_key` B-tree to satisfy
  `ORDER BY title_key LIMIT 20`; it now filters on the normalized key and no
  longer performs the case-insensitive display comparison. Rare Release terms
  are served by the same normalized key (planner may still prefer the ordering
  index when the term matches many rows).
- Result sets are unchanged: `name_key LIKE '%common artist 42%'` and
  `display_name ILIKE '%common artist 42%'` returned the same 372 Artists at the
  200,000-Artist stage.
- These are single-statement measurements on a disposable synthetic catalog, not
  a mixed-load latency budget or a production-scale qualification. No blanket
  index was added: the existing `0045`/`0046` normalized-key indexes are now
  reachable by the actual compatibility predicates.
