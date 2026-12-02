# nginx edge harness — non-root Ubuntu 24.04 reproduction

Date: 2026-12-01 (America/Chicago)

## Environment

- `ubuntu:24.04` container
- nginx `1.24.0 (Ubuntu)`
- OpenSSL and Python 3.12
- non-root user `runner`

## Failure reproduced

The original harness failed all four edge-routing tests:

```text
[emerg] open() "/var/log/nginx/error.log" failed (13: Permission denied)
nginx exited during startup
```

Cause: nginx's early/default error log plus the rendered template's own
`error_log /var/log/nginx/error.log crit;` server directive.

## Fix verification

After rewriting both log paths into the disposable prefix and passing `-e`:

```text
Ran 4 tests in 4.287s
OK
```

Full distribution gate in the same non-root environment:

```text
Ran 29 tests in 5.202s
OK (skipped=3)

PASS: local Markdown links (43 files).
PASS: nginx -t edge.conf
PASS: nginx -t auth.conf
PASS: nginx configuration syntax (nginx/1.24.0 (Ubuntu)).
NOT RUN: Docker Compose unavailable. Local checks are partial.
PASS: static/unit checks including edge routing. NOT a runtime/release qualification.
```

The three skips are Compose-dependent tests; Docker Compose is unavailable inside
the container. This is not a GitHub Actions result; a new CI run is required.
