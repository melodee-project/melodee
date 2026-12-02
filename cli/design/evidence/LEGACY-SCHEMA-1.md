# Legacy schema-1 export — observed format dossier

**Authority:** the authoritative `legacy-user-state.zip` supplied for migration
analysis, inspected read-only on the owner host. Its size (306,730 bytes) and
SHA-256 (`ff009fb23f0cc7dfdb7f95d822ea07418b28205d234044e1e27057a7bcaa4d80`)
match `design/evidence/reference-statistics.json` upstream. No row values,
titles, identifiers, account fields or credential material are reproduced here
or committed anywhere in this repository.

This dossier is the observed format, not a claim that the historical producer is
publicly specified. Anything not observed is marked unknown and is rejected when
non-empty rather than guessed.

## Archive layout

- One top-level directory entry: `legacy-user-state/` (mode `0o040700`).
- Thirteen regular files inside it, mode `0o100600`: `manifest.json` plus twelve
  NDJSON files.
- Members are deflated except empty files, which are stored.
- No symlinks, encryption, ZIP64, nested directories or extra members.

The CLI accepts either this single-root layout or a flat archive, but never a
mixture or a deeper tree.

## Manifest (`manifest.json`)

Exact key set, camelCase:

| Field | Type | Observed value/shape |
|---|---|---|
| `schemaVersion` | integer | `1` |
| `generatedAt` | string | `2026-11-24T21:01:57.081161Z` (UTC RFC 3339, 6-digit fraction) |
| `generator` | object | `{name, version}`; `melodee-legacy-user-state-export`, `1.0.0` |
| `source` | object | `{facts, fingerprint}`; both non-empty strings, fingerprint 64 hex |
| `referenceOnly` | object | `{PlayQues:{count,reason}, absentTables:{count,reason}}` |
| `checksums` | object | exactly the 12 NDJSON names → 64-char SHA-256 hex |
| `counts` | object | exactly the 12 NDJSON names → declared row count |

`manifest.json` is not itself checksummed and the manifest is not signed.
Checksum verification proves consistency with the manifest, not authenticity.

## Members and row schemas

| Member | Rows | Row schema |
|---|---:|---|
| `users.ndjson` | 3 | observed |
| `groups.ndjson` | 1 | observed |
| `group-members.ndjson` | 0 | **unknown** |
| `catalog-evidence.ndjson` | 1,919 | observed |
| `entity-states.ndjson` | 2,290 | observed |
| `track-plays.ndjson` | 1,587 | observed |
| `playlists.ndjson` | 0 | **unknown** |
| `playlist-items.ndjson` | 0 | **unknown** |
| `smart-playlists.ndjson` | 0 | **unknown** |
| `bookmarks.ndjson` | 0 | **unknown** |
| `playback-settings.ndjson` | 0 | **unknown** |
| `equalizer-presets.ndjson` | 0 | **unknown** |

### `users.ndjson` (observed)

Exact keys: `publicId`, `username`, `email`, `credential{algorithm,hash}`,
`isAdmin`, `isEditor`, `enabled`, `locked`, `blacklisted`, `createdAt`,
`updatedAt`, `description`, `preferredLanguage`, `preferredTheme`, `timeZoneId`.
`description`/`preferredLanguage`/`preferredTheme` may be null. Credential values
are never emitted and never imported.

### `groups.ndjson` (observed)

Exact keys: `publicId`, `name`, `createdAt`, `updatedAt`.

### `catalog-evidence.ndjson` (observed)

A tagged union on `kind`; all keys are present, with nullable values where
noted.

- `artist`: `kind`, `publicId`, `artist`, `artistMbid` (null).
- `release`: `kind`, `publicId`, `artist`, `artistMbid` (null/string), `release`,
  `releaseDate` (`YYYY-MM-DD`), `releaseMbid` (null/string).
- `track`: the release fields plus `title`, `trackMbid` (null), `trackNumber`
  (integer), `durationMs` (integer), `fileSize` (integer), `legacyFileHash`
  (non-empty string).

Observed counts: 9 artists, 6 releases, 1,904 tracks; 1,523 tracks have an Artist
MBID, 930 have a Release MBID, **0** have a Track MBID; 230 have no provider ID
at all. The legacy hash algorithm and byte domain are unknown and are not
interpreted.

### `entity-states.ndjson` (observed)

Exact keys: `createdAt`, `updatedAt`, `entity` (`artist`/`release`/`track`),
`entityPublicId`, `userPublicId`, `starred`, `hated`, `pinned`, `rating`
(integer), `playCount` (integer), `lastPlayedAt` (null or timestamp).
Observed: 2,275 Track states, 9 Artist states, 6 Release states; every row has
catalog evidence of the same kind and a known user; `(userPublicId,
entityPublicId)` is unique in this sample.

### `track-plays.ndjson` (observed)

Exact keys: `playedAt`, `trackPublicId`, `userPublicId`, `durationSeconds`
(integer or null), `completed` (boolean). Every row references Track evidence
and a known user. Rows have no event identifier, so identical rows are retained
and never collapsed by the inspector.

## Dates and timestamps

- `releaseDate`: full `YYYY-MM-DD` for all release/track rows; absent (not null)
  for artist rows.
- Entity/play/user timestamps: UTC `YYYY-MM-DDTHH:MM:SS[.fraction]Z`. The
  observed fraction is 6 digits; one member uses no fraction. Offsets other than
  `Z`, leap seconds and impossible dates are rejected.
- Accepting only these observed forms is deliberate: a future partial-date or
  offset form fails closed until its schema is observed and documented.

## Evidence invariants checked by `melodee legacy verify`

- Manifest field set, schema version, generator/source/reference metadata,
  checksum and count coverage.
- Per-member SHA-256 against the manifest and exact non-empty NDJSON row counts.
- Exact per-kind catalog-evidence key sets and types; exact user/group/state/play
  key sets and types.
- Every entity-state reference resolves to evidence of the same kind and to a
  known user.
- Every play reference resolves to Track evidence and a known user.
- No duplicate evidence public ID; duplicates with differing data are reported as
  contradictory; duplicate `(user, entityPublicId)` state keys are rejected.
- Missing provider IDs are counted, not rejected; repeated identity candidates
  are counted, never resolved.
- A non-empty member with no observed schema fails closed.

## Deliberate limitations

- The manifest is unsigned; integrity only proves agreement with the manifest.
- Seven empty members have no observed schema. A non-empty one is unsupported.
- `legacyFileHash`, `source.facts` and `source.fingerprint` semantics are not
  interpreted.
- No credential, role, lock flag or account linkage is imported or output.
- No canonical resolution, no server apply, no mutation: `verify` is a local
  preparation report only.
