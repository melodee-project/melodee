# Security

The consolidated 1.0.0 baseline is **not security-reviewed, qualified or
supported for production**. Do not expose it to the internet. A successful build
does not invalidate any open finding in the private independent-review backlog.

## Reporting a vulnerability privately

The intended private route is **GitHub Private Vulnerability Reporting** for
`melodee-project/melodee`:

```text
https://github.com/melodee-project/melodee/security/advisories/new
```

**Current verified state: disabled.** On 2026-12-02 (UTC) the repository setting
was read with:

```sh
gh api repos/melodee-project/melodee/private-vulnerability-reporting
# {"enabled":false}
```

Because the route is not enabled, this file must not tell a reporter to use it
as if it worked. Do **not** publish vulnerability details, credentials, private
media, exploit code or raw logs in a public issue, discussion or pull request
while the private route is unavailable. Report privately to the repository owner
through a channel you have independently established; record that the GitHub
route is unavailable so the report is not lost.

Enabling the route is an owner action (a repository setting change; the
automation agents in this repository must not change GitHub settings):

```sh
gh api -X PUT repos/melodee-project/melodee/private-vulnerability-reporting -F enabled=true
```

After enabling, verify it without publishing a real report:

```sh
python3 scripts/security-route.py check
# PASS: private vulnerability reporting is enabled for melodee-project/melodee
```

`scripts/security-route.py` only reads the setting; it never creates an advisory
or publishes anything. Evidence: `design/evidence/security-reporting.md`.

## Supported versions

Only an explicitly qualified distribution release is supported. The current
`versions.lock.json` status is `starter`; no image is published and no
production support, response SLA or coordinated-disclosure deadline is claimed.
The supported source baseline is the single `1.0.0` product version with API
`1.0.1`; component CalVer values are not a support commitment. Older commits,
unpublished local candidates and the legacy C# implementation are unsupported.

Reports should include the affected component, the exact source revision from the
image/API build identity and a minimal reproduction that contains no credentials
or private media.

## Supply-chain controls

- First-party container bases are pinned by multi-arch index digest with a
  visible tag; `scripts/base-images.py --check` gates the pins and
  `--check-remote` proves a tag has not moved.
- Built images record the source commit, a dirty flag and a SHA-256 over the
  exact tracked working tree; candidate builds reject dirty inputs and the
  verifier re-reads the served UI `version.json`. See
  [docs/supply-chain.md](docs/supply-chain.md).
- GitHub Actions are pinned to full commit SHAs with version comments,
  `actions/checkout` does not persist credentials in ordinary jobs, and CI
  database major matches `versions.lock.json` (PostgreSQL 17).
- `scripts/node-audit.py` scans the committed Admin UI, Auth UI and website
  lockfiles; scanner failures are failures, and exceptions must be explicit,
  justified and expiring ([policy](config/node-audit-policy.json)).
- The bundled PostgreSQL profile creates a non-superuser `melodee_app` database
  owner; the container bootstrap superuser is not used by the API.
