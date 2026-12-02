# Performance and endurance qualification

## Retained evidence

The remediation branch already contains synthetic staged benchmarks at 40K,
150K and 550K catalog records, random-sampling and first-page search measurements,
ingestion rollup budgets, chart budgets and a bounded soak run. Those artifacts
remain historical evidence and were not regenerated at scale in this session.

## Changes in this corrective pass

- Exact-byte reuse now performs the semantic identity check before skipping
  decode/publication. The counter set records discovery, tag probe, media probe,
  decode skip, fingerprint, hash bytes, existing-object verification,
  publication, exact reuse and conflict review so the optimization can be
  compared per normalization profile.
- Export is bounded to 200,000 rows; that is a memory-safety bound, not a
  throughput or streaming claim.
- JWKS refresh is single-flight with a cooldown; device budgets are atomic;
  anonymous admission is bounded.

## Re-executed resource probes (2026-12-02)

`api/scripts/resource_probe.py` against the final release binary and a disposable
PostgreSQL, 7,500 mixed requests at concurrency 8 (search, MQL, history,
statistics, playlists, export every 250th request).

| Scale | Requests | Failures | p50 | p95 | p99 | Max RSS | Max PSS | FDs | Threads |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 40,000 | 7,500 | 0 | 3.1 ms | 107 ms | 112 ms | 99.6 MB | 97.0 MB | 34 | 25 |
| 150,000 | 7,500 | 0 | 5.6 ms | 365 ms | 390 ms | 300.0 MB | 297.3 MB | 34 | 25 |
| 550,000 | 7,500 | **30** | 17.1 ms | 1,043 ms | 1,085 ms | 213.2 MB | 210.6 MB | 34 | 25 |

The 550K run produced exactly **one failure per whole-state export slot**
(30 exports in 7,500 requests). A targeted diagnostic shows the response is
HTTP **400** `invalid_import`:

```text
export exceeds the 200000-row bound; export in smaller scopes
```

This is a deliberate bounded refusal, not a timeout, crash or memory breach.
All successful requests stayed within the 512 MiB process budget, 1,024 FDs and
256 threads, with no child process leak. The practical defect is that a 550K
account has no whole-state export path: the API refuses at the row cap and does
not publish a smaller-scope export control, so the error text was also misleading.
The message was corrected after the probe to state that the account state is too
large for a single whole-state export (rather than suggesting a nonexistent
"smaller scopes" control), and a unit regression test
(`export_bound_tests::over_cap_export_reports_the_truthful_condition`) locks the
message. The row-cap behavior itself is unchanged. This is
recorded for DATA-25/DATA-27; no 550K export success is claimed. Artifacts: `resource-probe-40k.json`, `resource-probe-150k.json`,
`resource-probe-550k.json`.

## Not qualified

- The 550K export failures above; no representative real-media corpus was used.
- The 24-hour mixed-load composed-stack endurance requirement was not executed.
  The existing 6.8-minute run is not a substitute.
- Whole-system RSS/PSS, cgroup/child-process memory, swap, NAS/network I/O and
  retention growth were not re-captured.

These remain explicit qualification gaps; no capacity claim is made.
