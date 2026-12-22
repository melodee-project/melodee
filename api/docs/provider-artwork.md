# Artwork URL acquisition

An administrator with `admin_catalog` may ask the API to download an image from a
URL:

```http
POST /api/v1/admin/artworks/release/{release_id}/fetch
Content-Type: application/json

{"url":"https://imgs.search.brave.com/.../cover.jpg"}
```

Any public HTTPS image URL is accepted by default. Public HTTP, credentials in
URLs and redirects are refused. Resolution must produce public addresses;
loopback, private, link-local, multicast and reserved destinations are rejected.
The resolved address is pinned into the request client, the request has a
15-second timeout, and the body is bounded to `MELODEE_ARTWORK_MAX_BYTES`
(default 50 MiB). Fetched bytes must be
JPEG/PNG and still pass the normal `ffprobe` validation, square cropping and
100/250/500 derivative publication; no downloaded bytes bypass the artwork
pipeline.

An optional allowlist restricts outbound hosts when an operator wants that:

```bash
export MELODEE_ARTWORK_PROVIDER_HOSTS=coverartarchive.org,archive.org
```

When set, only the listed hosts are accepted. Leaving the variable unset or empty
does not disable artwork URL fetching; it allows any public HTTPS image URL.
Loopback HTTP is available only for an explicitly allowlisted loopback host so
controlled tests can serve a local image.

Transient failures (429/5xx/transport) are retried at most twice with
`Retry-After`-aware, capped backoff (2 s maximum per delay). The provider circuit
tracks repeated transport/status/content failures per host and administrators can
list or reset it; client-policy rejections such as malformed, credentialed or
non-public URLs do not open the circuit. Real provider terms, rate limits and
coverage remain qualification work (S2-03/S2-05). See
[ADR-0096](../../design/ADR/0096-public-https-artwork-image-fetch.md).
