# Full API quality gate

Command (run from `api/`, with a disposable PostgreSQL URL supplied by the
repository harness):

```sh
bash scripts/dev-db.sh exec python3 scripts/do-prechecks.py
```

## Verdict

```text
35 checks: 35 passed, 0 failed, 0 skipped, 0 warnings   total 114.0s (compile time included)
RESULT: PASS — all checks executed and passed.
```

Exit code: `0`. The literal log is retained as `API-GATE-literal.log` (it contains
only local tool output; no credentials).

## Relevant check results

- `fmt`, `clippy`, `build`: clean; clippy warnings are errors.
- `unit`, `doctests`, `suite:*`: all executed suites passed, including
  `suite:database` 86 passed / 1 skipped and `suite:ingest` **36 passed**.
- `deny`: licences, bans and sources OK.
- `advisories`: **no known advisories** for the resolved graph. `sha2 0.11.3` and
  `pin-project-lite 0.2.19` replace the yanked `0.11.2`/`0.2.18`; advisory checking
  was not disabled and no exception was added.
- Contract, version, migration, layering, hygiene, database-rule, Python lint and
  release-workflow checks passed.

The gate itself notes that deterministic suites cannot prove a real corpus, NAS
semantics, external providers/clients, production restore, hosted CI or sustained
scale. Those remain explicit qualification gates, not passes.
