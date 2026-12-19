# Provider readiness evidence

## Implemented boundaries

- Public HTTPS image URLs are accepted by default; an optional
  `MELODEE_ARTWORK_PROVIDER_HOSTS` allowlist restricts hosts when set.
- Loopback HTTP is accepted only for an explicitly allowlisted loopback host used
  by controlled tests.
- Credentials in URLs rejected; redirects disabled.
- DNS results must be public unless an explicitly allowlisted loopback test host
  applies; the address is pre-resolved and pinned.
- 15 s request timeout; at most two retries for `429`/`5xx`/transport errors with
  bounded `Retry-After`/backoff (≤2 s per delay).
- 10 MiB response cap, JPEG/PNG content type, bounded streaming body.
- Provider circuit tracks failures and opens after repeated errors, with admin
  list/reset.
- Provider wait occurs in the fetch operation, not unbounded ingestion: artwork
  failure is classified/retried by the caller.

## Verified locally

- Public HTTPS URL policy accepted without an allowlist; private, loopback,
  credential-bearing and public HTTP URLs rejected with `invalid_provider_url`.
- Allowlisted loopback fetch, validation, publication and derivative serving.
- Unlisted host when an allowlist is configured, hostname suffix spoofing and
  public HTTP rejected with `invalid_provider_url`.
- Circuit opens after repeated failures, cooldown blocks, success resets.
- Credentials/URLs are not persisted in reports.

## Not verified

- Live provider credentials/terms/rate limits and real 429/`Retry-After`.
- Explicit timeout, malformed-body, missing-field, ambiguous-match and cache
  behavior against a real provider.
- DecentDB/MusicBrainz database; see [decentdb-adapter.md](../../../docs/decentdb-adapter.md).

Mock-success evidence is not provider qualification.
