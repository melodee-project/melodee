# Final candidate 103 — `work/audit-remediation-102`

> **Historical candidate (2026-12-03, `work/audit-remediation-102`).** This is a
> snapshot of a past locally qualified candidate (`1.0.0`/API `1.1.0`) when the
> lock was `starter` and no image was published. It is retained as history and
> is not the current source identity. The current baseline is product/contract
> `1.7.0` on `sph.2026-12-11.01`, with `versions.lock.json` status `candidate`
> and all six images pinned and published; still not production-qualified.

Status: **locally qualified remediation candidate**. Not merged, pushed, tagged,
published, deployed or independently accepted. `versions.lock.json` remains
`starter`; no component image pin is qualified.

## Tested source

| Item | Value |
|---|---|
| Branch | `work/audit-remediation-102` |
| Application source commit | `84690a1154720a4cad191d92c74baaba72d834ab` |
| Qualification run | `q102-final103` (clean build, `--require-clean`) |
| Product version | `1.0.0` |
| API / Admin UI / Auth UI / CLI | `1.1.0` / `2026.11.0-rc.0` / `2026.11.0-rc.0` / `2026.11.0-rc.1` |
| OpenAPI | `1.1.0`, 176 paths / 201 operations / 247 schemas |
| OpenAPI SHA-256 | `7ec27e49e48dc5babaff66cfb4d61e3a2675726fbde8a233b68afef28b3c3988` |
| Baseline `main` / `v1.0.0` | `6aec18c46a412a7ece6017c5ca7de8226b779757` (unchanged) |

Built from the clean application candidate at `84690a1` in qualification run
`q102-final103`. Component image IDs:

| Component | Image ID | Build-input digest |
|---|---|---|
| API | `sha256:4dc7e6c2e98b58a14cff4400a89d623046ef23a3efd8639a6e6dfd1e3c4512c0` | `sha256:4142430b8c0b876cb9ff9047e3082782a15667d92126fa7cbd3f3e35341f75f4` |
| Admin UI | `sha256:3777dc7c1144b34fa6d00c03beeb8157bc1f39f487f6ad6e3b006c5051b5d253` | `sha256:844db8bc74c0479f6a803333083dc43959549b088aac0275f97b16c64681134c` |
| Auth UI | `sha256:9677d51965256bb20cfdcf55625f5487e6ccd47225367096ba2574a8d9c6e61d` | `sha256:2f21aad7c1e1e0b1d624a7100068d87fe116d76881f27aa255e7267b7a1a851b` |
| CLI | `sha256:1a0ae30a97be572fbd1e5e3b5add0778429b3a8608a86cbd2cf8a394576e3c2a` | `sha256:5a38a419fda2f769456449703ab671544f4baad6735e21afea0fe60bccfa827c` |

Manifest: `dev/qualification/q102-final103/candidate.json` on the host.

## Gate results (implementer evidence)

| Gate | Result |
|---|---|
| API full prechecks (disposable PostgreSQL) | **PASS 35/35**, 0 failed, 0 skipped (101.9 s) |
| API unit / database / ingest / api_v1 | 263 / 87 (+1 skip) / 36 (+1 skip) / 92 |
| Admin UI component gate | **PASS** except the mock-API e2e run, which could not bind port 8080 because an unrelated user process (`mitmproxy`) owns it |
| Admin UI real-stack browser suite | **17 passed, 0 failed**, 3 scale tests skipped by design |
| Admin UI 500K scale suite | **3/3 passed** (500,002 tracks; first page 945 ms) |
| Auth UI component gate | **PASS** |
| Auth UI real-stack authentication suite | **6/6 passed twice consecutively** (44.8 s, 44.3 s) |
| CLI full gate | **PASS 17/17** |
| Contract drift / version consistency | **PASS** |
| Restricted `melodee_app` role | **PASS**: no SUPERUSER/CREATEDB/CREATEROLE/REPLICATION/BYPASSRLS; CREATE TABLE/ROLE/DATABASE denied |
| DATA-11 exact-byte activity | **PASS** |
| DATA-17/DATA-08 failure windows | **PASS 10/10 + recoveries** |
| DATA-25 composed export cancellation | **PASS**; recovery 3.4 s of 60 s |
| DATA-27 40K/150K/550K matrix | **PASS**; no failures |
| DATA-28 30-minute composed endurance | **PASS**: 24,531 requests, 0 failures, 29 per-minute samples, recovery 3.5 s |

## Verdicts

- **Synthetic local development: GO.**
- **Small copied-music testing: CONDITIONAL GO** under the documented 100-file
  disposable-copy procedure, with originals outside storage and external items
  accepted.
- **Merge readiness: CONDITIONAL.** All locally executable mandatory gates and
  both real-stack browser suites pass on the final candidate. Independent
  reviewer acceptance is still required.
- **Public release readiness: NO-GO.** Real-media/NAS, 24-hour endurance, ARM64,
  published immutable images, off-host recovery, live providers,
  physical/synchronized WebAuthn and human assistive-technology review remain
  external.

## Explicit limitations

- The Admin UI standard gate's mock-API e2e could not start because port 8080 is
  occupied by an unrelated user process; that check was not counted as a pass.
  The real-stack Admin suite and the scale suite passed separately.
- One `api_v1` test failed once in a concurrently loaded full run, passed in
  isolation, and the full suite passed 92/92 on a clean rerun.
- 24-hour endurance, real media and NAS are not claimed.
