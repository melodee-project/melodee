# Synthetic scale evidence

> **Historical measurement (2026-11-30, API 1.0.0).** This run predates the
> current 1.7.0 pin. It remains evidence for bounded read behaviour, not for the
> current contract surface. The measured navigation included the era's
> capability probes; the current boundary makes one authenticated principal read
> instead.

Requirement: a synthetic library with at least 500,000 canonical Track
identities (or a documented equivalent), with no full-catalog download, bounded
cursor navigation, stable identity, aborted stale searches and missing/partial
coverage not treated as zero.

## Method

`MELODEE_SCALE=1 bash tests/integration/run.sh --grep "bounded catalog|global search|seeded count"`

The disposable real-stack harness creates a temporary PostgreSQL cluster, seeds
500,000 additional synthetic `track` rows (`Scale Track 1…500000`) plus the two
integration Tracks, starts the pinned API (`melodee-api` 1.0.0, commit `f77dba9…`)
and a Vite server proxying to it, then runs Playwright against the real API.

## Result — PASS (2026-11-30)

```text
integration: seeding 500000 scale Tracks (synthetic only)
{"scaleTracks":"500000","firstPageMs":861,
 "firstPageResponses":[
   {"url":".../api/v1/tracks?limit=50","bytes":5360},
   {"url":".../api/v1/tracks?limit=50&cursor=f19b1d7d-…","bytes":5363}],
 "nodeRows":51,"heapBytes":33100000}
{"catalogKpiTracks":"500,002"}
3 passed
```

- First page Tracks: 50 data rows + header, 5,360-byte JSON response; 861 ms from
  navigation to H1 (includes app boot and the era's capability probes).
- Next page used a cursor and returned 5,363 bytes; the footer states
  “no total reported”.
- DOM rows remained 51; JS heap ≈ 33 MB; no full-catalog response (all
  `/api/v1/tracks` responses were under 1 MB and sent `limit=50`).
- Global search for a scale Track remained bounded to the returned page.
- Catalog report returned 500,002 Tracks from the server; the UI did not
  aggregate the catalog in the browser.

## Limits

This proves bounded read behaviour against a large synthetic identity set. It
does not prove rendering performance at 500k rows (which the UI never loads
wholesale), real-media scale, NAS latency, or production database tuning. The
fixture uses synthetic metadata and a small synthetic object file, never
production media.
