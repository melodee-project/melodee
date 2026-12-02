# Provider readiness evidence

## Implemented boundaries

- Explicit artwork-provider host allowlist; HTTPS except loopback HTTP in tests.
- Credentials in provider URLs rejected; redirects disabled.
- DNS results must be public for non-loopback hosts; URL is pre-resolved.
- 15 s request timeout; at most two retries for `429`/`5xx`/transport errors with
  bounded `Retry-After`/backoff (≤2 s per delay).
- 10 MiB response cap, JPEG/PNG content type, bounded streaming body.
- SSH? no subprocess here; provider circuit tracks failures and opens after
  repeated errors, with admin list/reset.
- Provider wait occurs in the fetch operation, not unbounded ingestion: artwork
  failure is classified/retried by the caller.

## Verified locally

- Allowlisted loopback fetch, validation, publication and derivative serving.
- Non-allowlisted host, hostname suffix spoofing and public HTTP rejected with
  `invalid_provider_url`.
- Circuit opens after repeated failures, cooldown blocks, success resets.
- Credentials/URLs are not persisted in reports.

## Not verified

- Live provider credentials/terms/rate limits and real 429/`Retry-After`.
- Explicit timeout, malformed-body, missing-field, ambiguous-match and cache
  behavior against a real provider.
- DecentDB/MusicBrainz database; see [decentdb-adapter.md](../../../docs/decentdb-adapter.md).

Mock-success evidence is not provider qualification.
