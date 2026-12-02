# Security

The consolidated 1.0.0 baseline is not security-reviewed, qualified or supported
for production. Do not expose it to the internet. A successful baseline build
does not invalidate any open finding in the private independent-review backlog.

Use the GitHub repository's private vulnerability reporting if enabled; otherwise
contact a project maintainer privately. Do not disclose credentials, private
media, exploit details, raw logs or personal data publicly, and do not attach
unreviewed reproduction material to a public issue. Record supported versions and
a verified reporting route before the first release.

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

Security reports should include the affected component, the exact source
revision from the image/API build identity, and a minimal reproduction that does
not contain credentials or private media.
