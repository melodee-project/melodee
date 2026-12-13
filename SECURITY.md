# Security

The current 1.7.0 candidate is **not security-reviewed, qualified or supported
for production**. Do not expose it to the internet. The owner authorized
production deployment of the pinned candidate on 2026-12-11, but that deployment
authorization is not a security review or a qualification claim. Publication of
the pinned images does not change that, and a successful build does not
invalidate any open finding in the private independent-review backlog.

## Reporting a vulnerability privately

The intended private route is **GitHub Private Vulnerability Reporting** for
`melodee-project/melodee`:

```text
https://github.com/melodee-project/melodee/security/advisories/new
```

**Current verified state: enabled.** On 2026-12-02 (UTC) the repository setting
was read with:

```sh
gh api repos/melodee-project/melodee/private-vulnerability-reporting
# {"enabled":true}
python3 scripts/security-route.py check
# PASS: private vulnerability reporting is enabled for melodee-project/melodee
```

Use the private form above for any suspected vulnerability. Do **not** publish
vulnerability details, credentials, private media, exploit code or raw logs in a
public issue, discussion or pull request. If the private form is ever
unavailable, report privately to the repository owner through a channel you have
independently established and record that the GitHub route was unavailable so the
report is not lost.

The setting remains an owner-controlled GitHub setting. Verify (never enable
blindly) with `python3 scripts/security-route.py check`; the script only reads
the setting and never creates an advisory.

`scripts/security-route.py` only reads the setting; it never creates an advisory
or publishes anything. Evidence: `design/evidence/security-reporting.md`.

## Supported versions

Only an explicitly qualified distribution release is supported. No release is
qualified yet. The current `versions.lock.json` status is `candidate`: all six
images are pinned by digest and the four first-party images are published to
GHCR, but publication is not support and no production support, response SLA or
coordinated-disclosure deadline is claimed. The current source baseline is the
`1.7.0` product and contract version (API `1.7.0`, Admin UI `2026.12.2`, Auth UI
`2026.12.0`, CLI `2026.12.2`); component CalVer values are not a support
commitment. Older commits, other candidates and the legacy C# implementation are
unsupported.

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
- The bundled PostgreSQL profile runs the API as a separate restricted
  `melodee_app` role (no SUPERUSER/CREATEDB/CREATEROLE/REPLICATION/BYPASSRLS and no
  schema ownership). The bootstrap superuser is used only for one-shot migration
  and operator backup/restore and is never given to the long-running API.
