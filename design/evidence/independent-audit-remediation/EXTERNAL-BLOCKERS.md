# External blockers and qualification gaps

These items cannot be completed from this coding environment without external
resources, publication authority or owner hardware. They are not excuses for
unfinished code; the independently executable implementation is complete and the
component gates pass.

| Item | Requirement | Why blocked | Follow-up procedure |
|---|---|---|---|
| PROD-13 | Published, digest-pinned multi-architecture images and artifact-only clean-host install | Publication and image pushes are owner-authorized only; this session must not publish | Build from the committed revision with `python3 scripts/qualification.py prepare --run <id> --require-clean`, publish with the owner release workflow, populate `versions.lock.json` with hosted digests, install on a clean host |
| PROD-14 | NAS/root-squash storage profile (local composed first run now PASS) | No authorized representative NAS/root-squash environment | Run the composed first-run/storage matrix on the owner NAS profile with root-squash and record the result |
| PROD-15 | Live Telegram/SMTP/Google provider smoke | No production provider credentials/services | Configure controlled provider account; run official preflight and delivery smoke |
| PROD-19 | Off-host encrypted backup retrieval and representative RTO/RPO | No second authorized host/storage target | Copy the encrypted recovery point off-host, restore into an isolated environment, record timing |
| PROD-10 | Human screen-reader/high-contrast session | No isolated assistive-technology/speech desktop | Run the documented AT matrix with the owner's supported browser/AT pair |
| SEC-32 | Live Google OIDC and physical authenticator | No tenant credentials or hardware | Run the documented live OIDC and physical WebAuthn qualification |
| DATA-17 | NFS/NAS stale-handle, reconnect, root-squash | The local composed filesystem failure matrix passes; no representative NAS is available | Repeat the matrix on the authorized NAS profile or formally exclude it |
| DATA-27 | Real 40K/150K/550K media corpus | The synthetic 40K/150K/550K matrix is executed; generated catalog records are not real media | Use an authorized license-clean corpus and the documented benchmark profiles |
| DATA-28 | 24-hour composed endurance | A 30-minute composed run is executed; a shorter run is not a substitute | Run `scripts/qualification.py endurance --hours 24` on the candidate with restart/failure windows |
| NEW-07 ARM64 | Actual aarch64 execution | Host is x86_64 | Run the storage/source tests on an aarch64 host or emulator; the constant is now platform-correct |

The 24-hour endurance requirement is **not** claimed complete. The executed
30-minute composed run with per-minute resource sampling is bounded local
evidence, not a 24-hour qualification.
