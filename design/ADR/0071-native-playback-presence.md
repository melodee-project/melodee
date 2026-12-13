---
id: ADR-0071
title: "Native playback presence and unknown-duration Now Playing fallback"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - admin-ui
categories:
  - presence
  - playback
  - compatibility
  - reporting
summary: "Authenticated native stream activity refreshes bounded Now Playing presence, the OpenSubsonic now-playing notification is parsed leniently and from form bodies, and a Track without verified duration is shown for the grace window instead of being hidden."
date_recorded: "2026-12-12"
date_proposed: "2026-12-12"
date_accepted: "2026-12-12"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-12 session: all ADRs are approved and any remaining Proposed records must be marked Accepted."
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-12 session: all ADRs are approved and any remaining Proposed records must be marked Accepted."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines: []
related_adrs:
  - ADR-0016
  - ADR-0043
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-12. Implemented and covered by API integration tests (native stream presence, no play fact, unknown-duration store test and protocol parameter tests) plus Admin UI copy; no independent real-stack qualification is claimed."
---

# ADR 0071 — Native playback presence and unknown-duration Now Playing fallback

## 1. Context and problem statement

Now Playing was introduced as bounded operational presence inferred from an
OpenSubsonic `scrobble` with `submission=false`, plus verified Track duration.
Native clients send completed play events only (`POST /api/v1/plays`), and
MeloAmp is documented as a Native API client. A listener therefore played a
Track for longer than the grace window while the administrative view reported
zero sessions and an empty "Likely playing" list.

Three separate defects produced that result:

- no native path refreshed presence at all;
- `submission` compared case-sensitively against the literal `false`, so
  `False`, `0` or a form-encoded POST body did not select the now-playing path;
- the presence read joined the preferred asset and dropped any Track whose
  `duration_ms` was NULL, so a real presence row was invisible.

The state is operational, not a play fact: `listening_event` remains the
authoritative listening record, and streaming must never create a play.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Streaming must never create a play | [DECISIONS D24](../../api/design/DECISIONS.md); `api/src/http/api/stream.rs` | Presence is refreshed, no listening event is inserted |
| Native scrobbling is required for cutover | [DECISIONS D24](../../api/design/DECISIONS.md) | Native clients must be visible in Now Playing |
| Bounded operational state, no copied identity | existing `playback_presence` migration 0091 | Reuse the table and account/device key |
| Missing data is not zero | [10-statistics-and-reporting.md](../../api/design/architecture/10-statistics-and-reporting.md) | Unknown duration is shown, not treated as unplayable |
| Additive `/api/v1` contract | [ADR-0016](0016-ecosystem-versioning.md) | No published operation is removed or redefined |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Require MeloAmp to send a now-playing call | Clean protocol separation | The client is a separate repository and the server symptom remains | Rejected as the only fix |
| Infer presence from stream requests | Works for every native client with no client change | A prefetch or seek can create presence | Selected, documented as an inference |
| Drop unknown-duration Tracks from the read | Keeps the duration contract exact | A live session is hidden and the operator sees zero | Rejected |
| Add a native presence endpoint only | Explicit client contract | No client calls it yet; the reported symptom persists | Deferred follow-up |

## 4. Decision

1. An authenticated native `GET /api/v1/tracks/{track_id}/stream` request
   refreshes `playback_presence` for the caller's account and credential/session
   device key with protocol `native_api`. It never writes `listening_event`.
2. The OpenSubsonic `scrobble` adapter treats `false`, `0`, `no` (trimmed,
   case-insensitive) as the now-playing notification and accepts form-encoded
   POST parameters, with query parameters taking precedence.
3. `playback_presence` reads no longer require a verified duration. A Track with
   no known duration remains likely playing for the grace window from its last
   observation, and the administrative view labels the duration as unavailable.
4. The Jellyfin start/progress path records presence without requiring duration;
   only the completed-play record requires it, and a stop still clears presence.
5. The administrative description, empty state and derivation panel state that
   presence is inferred from protocol notifications, native stream activity and
   duration, and is not a play.

This is an inference, not authentication or identity evidence. The owner accepted
the mechanism on 2026-12-12: stream-derived presence is the desired product
behavior.

## 5. Rationale

The reporting objective is an operator-visible "who is likely playing" view.
A native client that streams bytes is the only server-observable start signal it
emits. Reusing the bounded presence table keeps the feature small and preserves
the separation between operational state and durable listening facts. Tolerating
common protocol spellings and form bodies removes needless client coupling.
Showing an unknown-duration session is more truthful than silently returning an
empty list.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0071-C01 | A stream request MUST NOT insert a `listening_event` or claim a play | V01 |
| ADR-0071-C02 | Presence MUST remain keyed by account and device/credential and expire by the grace rule | V02 |
| ADR-0071-C03 | A missing Track duration MUST NOT hide an otherwise live presence row | V03 |
| ADR-0071-C04 | Query parameters MUST win over a form body for protocol parameters | V04 |
| ADR-0071-C05 | The Admin UI MUST label an unknown duration instead of rendering `0:00` | V05 |

## 7. Consequences and trade-offs

### Positive consequences

- Native clients appear in Now Playing without a client release.
- The OpenSubsonic adapter is tolerant of common client encodings.
- Unknown-duration Tracks are visible and truthfully labelled.

### Negative consequences and risks

- A range request or prefetch can briefly imply playback. The grace window and
  the next Track/stop bound the effect.
- Presence rows are read-time expired; no janitor removes them yet.
- Deriving presence from streaming is a product choice the owner may reject.

### Compatibility and product behavior

Additive behavior only. Existing OpenSubsonic/Jellyfin semantics are preserved;
the documented meaning of "verified duration" in the Now Playing description is
revised to include an explicit unknown-duration fallback.

## 8. Security, privacy and data integrity

Presence is account-scoped and only exposed on `admin_reports` or to the
caller's own protocol view. A stream request is already authorized. No token,
path or contact address is copied into presence. The table stores no binary
object. Deleting a Track cascades presence; deleting an account cascades
presence. A presence write failure is logged and never fails playback or
ingestion.

## 9. Performance, memory and operational implications

One upsert per authenticated stream request; the key is `(account_id,
device_key)` and the read is bounded to 500 rows. The device key is derived from
the session or automation credential, so concurrent requests update the same row.
The administrative read remains filtered in SQL and by the grace rule. No new
background worker is introduced.

## 10. Implementation, migration and recovery

- `api/src/http/api/stream.rs` records native presence after a successful stream
  response.
- `api/src/compat/subsonic.rs` merges form bodies and parses falsey submissions.
- `api/src/compat/jellyfin.rs` records presence without requiring duration and
  only requires it for the completed play.
- `api/src/store/now_playing.rs` reads a nullable duration and falls back to the
  grace window.
- `admin-ui/src/features/reports/NowPlayingPage.tsx` labels unknown duration and
  updates the derivation copy.
- No migration is required; the existing `playback_presence` schema is reused.
- Rollback is a code revert; existing presence rows remain valid.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0071-C01 | `native_stream_records_now_playing_presence_without_a_play_fact` | presence row exists; `listening_event` count is 0 | Passed |
| V02 | ADR-0071-C02 | `store::now_playing::tests` and API now-playing test | expiry and account/device scope hold | Passed |
| V03 | ADR-0071-C03 | `unknown_duration_falls_back_to_the_grace_window` | row is likely playing through the grace window | Passed |
| V04 | ADR-0071-C04 | `protocol_param_tests` | form parameters merge; query wins | Passed |
| V05 | ADR-0071-C05 | Admin UI typecheck/build; page copy review | "Duration unavailable" is rendered | Passed (build); visual review pending |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Related | [ADR-0016](0016-ecosystem-versioning.md) | Additive behavior under `/api/v1` |
| Related | [ADR-0043](0043-instance-wide-statistics-surface.md) | Instance-wide reporting and presence scope |
| Requirement | [DECISIONS D24](../../api/design/DECISIONS.md) | Native scrobbling and compatibility are required |
| Evidence | `api/tests/api_v1.rs` native presence test | No play fact from streaming |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-12 | Proposed | Coding agent | Owner objective: "Now Playing does not work as expected"; stream-derived presence presented for acceptance |
| 2026-12-12 | Accepted | Project owner | Owner instruction: all ADRs are approved. |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction. The presence feature had no governing ADR
before this record. The owner accepted authenticated stream refresh as a presence
signal on 2026-12-12. A future native explicit presence operation may still
replace or augment it; that is an implementation follow-up, not an acceptance
gap.
