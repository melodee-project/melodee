# DecentDB provider adapter boundary

The native API does not open a DecentDB file directly. It consumes a bounded,
read-only candidate export through `metadata::from_decentdb_export`, then applies
the existing snapshot validation, activation, cache, budget and manual-decision
policy.

## Required export shape

A local MusicBrainz-derived snapshot must expose a read-only table or view named
`melodee_provider_candidates` with:

| Column | Type | Required |
|---|---|---|
| `entity` | `artist`, `release` or `track` | yes |
| `external_id` | provider-scoped identifier | yes |
| `name` | display name/title | yes |
| `artist` | Artist context | optional |
| `year` | original year | optional |
| `duration_ms` | Track duration | optional |

Example:

```bash
decentdb export \
  --db /srv/melodee/musicbrainz.ddb \
  --table melodee_provider_candidates \
  --format json \
  --output /srv/melodee/musicbrainz-candidates.json
```

`from_decentdb_export` accepts the exported JSON array, an object with `rows`, or
the first `results[].rows` array. It ignores unknown columns, never stores a raw
provider body, enforces the snapshot byte/candidate/text bounds and validates
every candidate before activation.

`DecentDbAdapter` invokes `decentdb exec` with bound positional parameters against
that view, applies a hard subprocess timeout, parses the JSON result and filters
by entity/external id/artist. A fake executable fixture verifies the command
boundary without requiring a real database.

The conversion view/table is an explicit adapter contract. The upstream Melodee
DecentDB MusicBrainz schema is not copied into PostgreSQL, and this repository
does not yet claim compatibility with a particular upstream DecentDB schema
version. That conversion and a real database fixture remain qualification work;
the deterministic JSON contract is automated-test verified.

## What this does not prove

- MusicBrainz data accuracy or licensing for a particular dump.
- Compatibility with the production DecentDB file-format/schema version.
- Live CLI invocation, provider rate terms, credentials or network behavior.
- That a candidate is canonical; candidates still require the normal identity
  and manual-review rules.
