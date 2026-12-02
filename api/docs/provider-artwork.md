# Provider artwork acquisition

Provider artwork fetching is opt-in and bounded. Configure one or more explicit
hosts:

```bash
export MELODEE_ARTWORK_PROVIDER_HOSTS=coverartarchive.org,archive.org
```

Then an admin with `admin_catalog` may request:

```http
POST /api/v1/admin/artworks/release/{release_id}/fetch
Content-Type: application/json

{"url":"https://coverartarchive.org/release/.../front-500"}
```

The URL is fetched only when its host is in the allowlist. HTTPS is required for
non-loopback hosts, redirects are disabled, credentials in URLs are refused, and
the body is bounded to 10 MiB with a JPEG/PNG content type. Fetched bytes still
pass the normal `ffprobe` validation, square cropping and 100/250/500 derivative
publication; no provider bytes bypass the artwork pipeline.

Transient provider failures (429/5xx/transport) are retried at most twice with
`Retry-After`-aware, capped backoff (2 s maximum per delay). There is no
persistent circuit breaker yet, and DNS rebinding/private-address resolution is not
independently checked beyond the explicit host allowlist. Real provider terms,
rate limits and coverage remain qualification work (S2-03/S2-05). Loopback HTTP is
accepted only so controlled tests can serve a local image.
