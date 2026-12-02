#!/usr/bin/env python3
"""Composed owner-testing rehearsal for the DATA-02/DATA-08 corrections.

Runs against a disposable qualification stack produced by
``scripts/qualification.py prepare`` + ``firstrun``. It exercises the
owner-facing journey that the two blockers prevented: shared-byte conflict
review, approved distinct Tracks, third/subsequent equivalent reimports,
independent listener state, reference-aware catalog state, worker
cancellation/retry, streaming and restart persistence.

Everything is synthetic and disposable. It never touches an owner library, NAS,
existing database or production installation.
"""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

from qualification import Qual, QualError, listener_token, sha256_file  # noqa: E402

CHECKS: list[dict] = []


def check(ok: bool, name: str, detail: str = "") -> None:
    CHECKS.append({"ok": bool(ok), "name": name, "detail": detail})
    print(f"{'PASS' if ok else 'FAIL'} {name}{f' — {detail}' if detail else ''}", flush=True)
    if not ok:
        raise QualError(name)


def items(body) -> list:
    if isinstance(body, list):
        return body
    for key in ("items", "results", "tracks", "artists", "releases", "volumes"):
        value = body.get(key) if isinstance(body, dict) else None
        if isinstance(value, list):
            return value
    return []


def wait_job(qual: Qual, token: str, job_id: str, timeout: int = 300) -> dict:
    deadline = time.time() + timeout
    last: dict = {}
    while time.time() < deadline:
        status, body = qual.json(f"/api/v1/admin/jobs/{job_id}", token=token)
        if status != 200:
            raise QualError(f"job {job_id} read failed: HTTP {status} {body}")
        last = body if isinstance(body, dict) else {}
        if isinstance(last.get("job"), dict):
            last = {**last, **last["job"]}
        if str(last.get("state", "")).lower() in {
            "completed", "succeeded", "failed", "cancelled", "canceled"
        }:
            return last
        time.sleep(1)
    raise QualError(f"job {job_id} did not finish (last state {last.get('state')})")


def enqueue_ingest(qual: Qual, token: str, volume: str, source: str) -> str:
    status, body = qual.json(
        "/api/v1/admin/jobs/ingest",
        method="POST",
        token=token,
        content_type="application/json",
        body=json.dumps({
            "volume": volume,
            "sourcePath": source,
            "generation": 1,
            "currentYear": 2026,
            "mainArtistKind": "group",
            "creditKind": "group",
        }).encode(),
    )
    check(status == 202, f"ingest queued for {source}", f"HTTP {status}")
    job = body.get("jobId") or body.get("job", {}).get("id")
    check(bool(job), "ingest response carries a job id")
    return str(job)


def all_tracks(qual: Qual, token: str, title: str | None = None) -> list[dict]:
    import urllib.parse
    suffix = f"?limit=100&q={urllib.parse.quote(title)}" if title else "?limit=100"
    status, body = qual.json(f"/api/v1/tracks{suffix}", token=token)
    check(status == 200, "catalog Track listing readable", f"HTTP {status}")
    return items(body)


def track_detail(qual: Qual, token: str, track_id: str) -> dict:
    status, body = qual.json(f"/api/v1/tracks/{track_id}", token=token)
    check(status == 200, f"Track {track_id[:8]} detail readable", f"HTTP {status}")
    return body


def find_track(qual: Qual, token: str, title: str, artist: str,
               exclude: set[str] | None = None) -> dict:
    exclude = exclude or set()
    matches = []
    for track in all_tracks(qual, token, title):
        if track.get("title") != title or track.get("id") in exclude:
            continue
        detail = track_detail(qual, token, track["id"])
        primary = [credit for credit in detail.get("credits", [])
                   if credit.get("role") == "primary_artist"]
        if any(credit.get("artistName") == artist for credit in primary):
            matches.append(detail)
    check(len(matches) == 1, f"exactly one Track matches {title!r} / {artist!r}",
          f"found {len(matches)}")
    return matches[0]


def reviews_for(qual: Qual, token: str, operation_id: str) -> list[dict]:
    status, body = qual.json("/api/v1/admin/reviews", token=token)
    check(status == 200, "administrative review queue readable", f"HTTP {status}")
    return [review for review in items(body)
            if str(review.get("operationId")) == operation_id]


def job_control(qual: Qual, token: str, kind: str) -> dict:
    status, body = qual.json("/api/v1/admin/job-controls", token=token)
    check(status == 200, "job controls readable", f"HTTP {status}")
    control = next((item for item in items(body) if item.get("kind") == kind), None)
    check(control is not None, f"{kind} job control present")
    return control


def set_job_paused(qual: Qual, token: str, kind: str, paused: bool) -> None:
    control = job_control(qual, token, kind)
    body = {
        "enabled": control.get("enabled", True),
        "paused": paused,
        "maxRunning": control.get("maxRunning", 4),
        "priorityDelta": control.get("priorityDelta", 0),
        "timeoutMs": control.get("timeoutMs", 600000),
        "maxAttempts": control.get("maxAttempts", 3),
        "retryDelayMs": control.get("retryDelayMs", 1000),
        "batchSize": control.get("batchSize", 1),
        "expectedRevision": control["revision"],
    }
    status, payload = qual.json(
        f"/api/v1/admin/job-controls/{kind}",
        method="PUT",
        token=token,
        content_type="application/json",
        body=json.dumps(body).encode(),
    )
    check(status == 200, f"{kind} job control set paused={paused}",
          f"HTTP {status} {payload}")


def generate_mp3(path: Path, frequency: int, title: str, artist: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    command = [
        "ffmpeg", "-hide_banner", "-loglevel", "error", "-y",
        "-f", "lavfi", "-i",
        f"sine=frequency={frequency}:duration=1:sample_rate=44100",
        "-ac", "2", "-c:a", "libmp3lame", "-b:a", "192k",
        "-metadata", f"title={title}",
        "-metadata", f"artist={artist}",
        "-metadata", f"album_artist={artist}",
        "-metadata", "date=2024",
        str(path),
    ]
    result = subprocess.run(command, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise QualError(f"ffmpeg fixture generation failed: {result.stderr.strip()}")


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--run", required=True, help="qualification run id")
    args = parser.parse_args(argv)

    qual = Qual(args.run)
    qual.wait_http()
    # The browser-issued interactive session carries the administrative
    # capabilities; the automation token deliberately does not.
    session_path = qual.cli_work / "session"
    admin = session_path.read_text(encoding="utf-8").strip()
    status, volumes = qual.json("/api/v1/admin/storage/volumes", token=admin)
    check(status == 200, "storage volumes readable", f"HTTP {status}")
    volume = items(volumes)[0]["id"]

    # -- synthetic fixtures (no album tag: directory names release titles) -----
    inbound = qual.library / "inbound" / "owner-rehearsal"
    if inbound.exists():
        shutil.rmtree(inbound)
    reference = inbound / "Reference Album" / "01 - Reference Tone.mp3"
    generate_mp3(reference, 660, "Reference Tone", "Artist Two")
    shared_source = inbound / "First Album" / "01 - Shared Recording.mp3"
    generate_mp3(shared_source, 440, "Shared Recording", "Artist One")
    shared_bytes = shared_source.read_bytes()
    shared_sha = sha256_file(shared_source)
    for album in ("Second Album", "Third Album", "Fourth Album", "Cancelled Album"):
        target = inbound / album / "01 - Shared Recording.mp3"
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(shared_bytes)
    check(
        sha256_file(inbound / "Second Album" / "01 - Shared Recording.mp3") == shared_sha,
        "equivalent fixtures share identical physical bytes",
        shared_sha,
    )

    # -- create the unrelated Artist Two entity --------------------------------
    reference_job = enqueue_ingest(qual, admin, volume, "owner-rehearsal/Reference Album")
    wait_job(qual, admin, reference_job)
    reference_track = find_track(qual, admin, "Reference Tone", "Artist Two")
    artist_two = None
    for credit in reference_track.get("credits", []):
        if credit.get("role") == "primary_artist":
            artist_two = credit.get("artistId")
            break
    check(bool(artist_two), "Artist Two canonical identity exists")

    # -- first shared-byte import and listener state ---------------------------
    first_job = enqueue_ingest(qual, admin, volume, "owner-rehearsal/First Album")
    wait_job(qual, admin, first_job)
    track_a = find_track(qual, admin, "Shared Recording", "Artist One")
    token = listener_token(qual, rate_track=track_a["id"])
    status, _ = qual.json(f"/api/v1/tracks/{track_a['id']}/favorite", method="PUT", token=token)
    check(status in (200, 204), "Track A favorite recorded", f"HTTP {status}")

    # -- reassign Track A's canonical identity to Artist Two -------------------
    status, body = qual.json(
        f"/api/v1/admin/tracks/{track_a['id']}/credits",
        method="PUT",
        token=admin,
        content_type="application/json",
        body=json.dumps({
            "revision": track_a["revision"],
            "credits": [{
                "artistId": artist_two,
                "role": "primary_artist",
                "position": 1,
                "billingText": "Artist Two",
            }],
        }).encode(),
    )
    check(status == 200, "Track A canonical identity reassigned", f"HTTP {status} {body}")
    track_a = track_detail(qual, admin, track_a["id"])
    primary = [c for c in track_a.get("credits", []) if c.get("role") == "primary_artist"]
    check(primary and primary[0].get("artistName") == "Artist Two",
          "Track A now carries Artist Two identity")

    # -- identical bytes, different semantic identity: explicit conflict -------
    conflict_job = enqueue_ingest(qual, admin, volume, "owner-rehearsal/Second Album")
    conflict_state = wait_job(qual, admin, conflict_job)
    pending = reviews_for(qual, admin, conflict_job)
    check(
        any(review.get("reasonCode") == "ingest.identity_conflict" for review in pending),
        "genuinely different semantic identity stays in conflict review",
        json.dumps([r.get("reasonCode") for r in pending]),
    )
    check(conflict_state.get("state") == "succeeded",
          "conflict-only run records no catalog effect failure",
          str(conflict_state.get("state")))
    shared = find_track(qual, admin, "Shared Recording", "Artist Two")
    check(shared["id"] == track_a["id"], "unrelated digest owner is not silently reused")

    # -- operator approval via the supported review + retry workflow -----------
    review = next(r for r in pending if r.get("reasonCode") == "ingest.identity_conflict")
    status, _ = qual.json(
        f"/api/v1/admin/reviews/{review['id']}/resolve",
        method="POST",
        token=admin,
        content_type="application/json",
        body=json.dumps({"state": "resolved",
                         "note": "approved distinct recording sharing verified bytes"}).encode(),
    )
    check(status in (200, 204), "operator resolves the conflict review", f"HTTP {status}")
    status, body = qual.json(
        f"/api/v1/admin/jobs/{conflict_job}/retry",
        method="POST",
        token=admin,
        content_type="application/json",
        body=json.dumps({"reason": "apply approved distinct identity"}).encode(),
    )
    check(status == 200, "approved distinct operation can be re-run", f"HTTP {status} {body}")
    wait_job(qual, admin, conflict_job)
    track_b = find_track(qual, admin, "Shared Recording", "Artist One", exclude={track_a["id"]})
    check(track_b["id"] != track_a["id"], "approved distinct Track created")

    digest = qual.psql(
        "SELECT content_digest FROM media_asset WHERE track_id = "
        f"(SELECT id FROM track WHERE public_id = '{track_b['id']}')"
    )
    owners = int(qual.psql(
        f"SELECT count(*) FROM media_asset WHERE content_digest = '{digest}'"
    ))
    check(owners == 2, "two canonical Tracks reference the same verified bytes", str(owners))

    # -- third and subsequent equivalent imports converge ----------------------
    third_job = enqueue_ingest(qual, admin, volume, "owner-rehearsal/Third Album")
    wait_job(qual, admin, third_job)
    check(not reviews_for(qual, admin, third_job),
          "third equivalent import opens no review")
    track_b = track_detail(qual, admin, track_b["id"])
    third_memberships = [m for m in track_b.get("memberships", [])
                         if m.get("releaseTitle") == "Third Album"]
    check(len(third_memberships) == 1, "third import adds exactly one membership")

    repeat_job = enqueue_ingest(qual, admin, volume, "owner-rehearsal/Second Album")
    wait_job(qual, admin, repeat_job)
    check(not reviews_for(qual, admin, repeat_job),
          "repeated equivalent import opens no review")
    track_b = track_detail(qual, admin, track_b["id"])
    second_memberships = [m for m in track_b.get("memberships", [])
                          if m.get("releaseTitle") == "Second Album"]
    check(len(second_memberships) == 1, "membership creation is idempotent")

    # -- independent listener state -------------------------------------------
    status, _ = qual.json(f"/api/v1/tracks/{track_b['id']}/favorite", method="PUT", token=token)
    check(status in (200, 204), "Track B favorite recorded independently", f"HTTP {status}")
    status, favorites = qual.json("/api/v1/favorites", token=token)
    check(status == 200, "favorites list readable", f"HTTP {status}")
    favorite_ids = {
        item.get("id") or (item.get("track") or {}).get("id") or item.get("trackId")
        for item in items(favorites)
    }
    check(track_a["id"] in favorite_ids and track_b["id"] in favorite_ids,
          "both independent favourites are preserved")
    state_a = track_detail(qual, admin, track_a["id"])
    state_b = track_detail(qual, admin, track_b["id"])
    check(state_a.get("favorite") is True and state_b.get("favorite") is True,
          "listener state is per canonical Track")

    # -- streaming both Tracks sharing the object ------------------------------
    status, payload, headers = qual.curl(
        f"/api/v1/tracks/{track_b['id']}/stream", token=token,
        headers={"range": "bytes=0-1023"},
    )
    check(status == 206 and len(payload) == 1024,
          "shared-byte Track B streams a byte range", f"HTTP {status}")
    status, full, _ = qual.curl(f"/api/v1/tracks/{track_b['id']}/stream", token=token)
    check(status == 200 and sha256_file_bytes(full) == shared_sha,
          "shared-byte Track B streams the original bytes", f"HTTP {status}")

    # -- worker cancellation and retry ----------------------------------------
    set_job_paused(qual, admin, "ingest", True)
    cancelled_job = enqueue_ingest(qual, admin, volume, "owner-rehearsal/Cancelled Album")
    status, body = qual.json(
        f"/api/v1/admin/jobs/{cancelled_job}/cancel",
        method="POST",
        token=admin,
        content_type="application/json",
        body=json.dumps({"reason": "rehearsal cancellation"}).encode(),
    )
    check(status == 200, "queued ingest job cancelled", f"HTTP {status} {body}")
    state = wait_job(qual, admin, cancelled_job)
    check(state.get("state") in {"cancelled", "canceled"}, "cancelled job state recorded")
    status, body = qual.json(
        f"/api/v1/admin/jobs/{cancelled_job}/retry",
        method="POST",
        token=admin,
        content_type="application/json",
        body=json.dumps({"reason": "rehearsal retry"}).encode(),
    )
    check(status == 200, "cancelled job retried", f"HTTP {status} {body}")
    set_job_paused(qual, admin, "ingest", False)
    state = wait_job(qual, admin, cancelled_job)
    check(state.get("state") == "succeeded", "retried job completes", str(state.get("state")))
    cancelled_track = find_track(qual, admin, "Shared Recording", "Artist One",
                                 exclude=set())
    check(cancelled_track["id"] == track_b["id"],
          "retried equivalent import reuses the canonical Track, never duplicates it")
    # Refresh the canonical view after the retried membership was committed.
    track_b = track_detail(qual, admin, track_b["id"])

    # -- restart persistence and post-restart convergence ----------------------
    qual.compose("restart", "api")
    qual.wait_http()
    status, favorites = qual.json("/api/v1/favorites", token=token)
    check(status == 200, "favorites survive restart", f"HTTP {status}")
    post_restart = enqueue_ingest(qual, admin, volume, "owner-rehearsal/Third Album")
    wait_job(qual, admin, post_restart)
    check(not reviews_for(qual, admin, post_restart),
          "post-restart equivalent import converges without review")
    track_b_after = track_detail(qual, admin, track_b["id"])
    check(len(track_b_after.get("memberships", [])) == len(track_b.get("memberships", [])),
          "membership set persists across restart")
    status, _, _ = qual.curl(f"/api/v1/tracks/{track_b['id']}/stream", token=token,
                             headers={"range": "bytes=0-255"})
    check(status == 206, "shared-byte streaming survives restart", f"HTTP {status}")

    result = {
        "schema": "melodee-owner-testing-rehearsal/1",
        "runId": qual.id,
        "checks": CHECKS,
        "passed": all(entry["ok"] for entry in CHECKS),
        "sharedDigest": digest,
        "trackA": track_a["id"],
        "trackB": track_b["id"],
        "sharedBytesSha256": shared_sha,
        "catalog": {
            "digestOwners": owners,
            "trackBMemberships": len(track_b_after.get("memberships", [])),
        },
    }
    output = qual.dir / "owner-testing-rehearsal.json"
    output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(f"\nPASS: composed owner-testing rehearsal ({len(CHECKS)} checks); evidence {output}")
    return 0


def sha256_file_bytes(payload: bytes) -> str:
    import hashlib
    return hashlib.sha256(payload).hexdigest()


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except QualError as error:
        print(f"\nFAIL: {error}", file=sys.stderr)
        sys.exit(1)
