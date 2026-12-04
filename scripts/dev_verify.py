#!/usr/bin/env python3
"""End-to-end verification of the local development stack.

Uses the real PostgreSQL, API, Admin UI, Auth UI, nginx edge, CLI container and
filesystem volume. Every check is exercised over the trusted HTTPS origin; no
mock service is started.

Run through `./scripts/dev verify` after `./scripts/dev up`.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import time
from pathlib import Path
from urllib.parse import quote

ROOT = Path(__file__).resolve().parent.parent
# An isolated qualification stack can reuse this verifier by pointing the dev
# root, env file and compose file at its own private namespace.
DEV = Path(os.environ.get("MELODEE_DEV_ROOT") or ROOT / "dev")
ENV_FILE = Path(os.environ.get("MELODEE_DEV_ENV_FILE") or DEV / "dev.env")
COMPOSE_FILE = Path(os.environ.get("MELODEE_DEV_COMPOSE_FILE") or ROOT / "compose.dev.yaml")
# Optional extra Compose files (qualification stacks add provider env).
COMPOSE_FILES = [Path(part) for part in
                 (os.environ.get("MELODEE_DEV_COMPOSE_FILES") or str(COMPOSE_FILE)).split(os.pathsep)]


def _dev_settings() -> dict[str, str]:
    """Read the private development settings so a custom namespace and ports work."""
    values: dict[str, str] = {}
    if ENV_FILE.exists():
        for line in ENV_FILE.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if not line or line.startswith("#") or "=" not in line:
                continue
            key, value = line.split("=", 1)
            values[key.strip()] = value.strip()
    return values


_SETTINGS = _dev_settings()
HOST = os.environ.get("MELODEE_DEV_HOSTNAME") or _SETTINGS.get("MELODEE_DEV_HOSTNAME") or "melodee.localhost"
PORT = int(os.environ.get("MELODEE_DEV_EDGE_PORT") or _SETTINGS.get("MELODEE_DEV_EDGE_PORT") or 8443)
MAILPIT_PORT = int(os.environ.get("MELODEE_DEV_MAILPIT_PORT") or _SETTINGS.get("MELODEE_DEV_MAILPIT_PORT") or 8025)
ORIGIN = f"https://{HOST}:{PORT}"
CA = Path(os.environ.get("MELODEE_DEV_CA") or DEV / "secrets/ca/dev-ca.crt")
PROJECT = os.environ.get("COMPOSE_PROJECT_NAME") or _SETTINGS.get("COMPOSE_PROJECT_NAME") or "melodee-dev"
EXPECTED_CONTRACT_SHA = __import__("hashlib").sha256(
    (ROOT / "api/openapi/v1/openapi.json").read_bytes()).hexdigest()

RESULTS: list[tuple[bool, str, str]] = []


def record(ok: bool, name: str, detail: str = "") -> None:
    RESULTS.append((ok, name, detail))
    print(f"{'PASS' if ok else 'FAIL'} {name}{f' — {detail}' if detail else ''}", flush=True)


def fail(message: str) -> None:
    print(f"\nVERIFICATION ABORTED: {message}", file=sys.stderr, flush=True)
    summary()
    raise SystemExit(1)


def summary() -> None:
    failed = [item for item in RESULTS if not item[0]]
    print(f"\n{len(RESULTS) - len(failed)}/{len(RESULTS)} checks passed", flush=True)
    if failed:
        print("Failures:", flush=True)
        for _, name, detail in failed:
            print(f"  - {name}: {detail}", flush=True)


def compose(*args: str, capture: bool = True, check: bool = True) -> subprocess.CompletedProcess[str]:
    files = [part for path in COMPOSE_FILES for part in ("-f", str(path))]
    return subprocess.run(
        ["docker", "compose", *files, "--env-file", str(ENV_FILE), "-p", PROJECT, *args],
        capture_output=capture, text=True, check=check, cwd=str(ROOT),
    )


def curl_raw(
    path: str,
    *,
    method: str = "GET",
    body: bytes | None = None,
    content_type: str | None = None,
    token: str | None = None,
    headers: dict[str, str] | None = None,
    output: Path | None = None,
    timeout: int = 30,
) -> tuple[int, bytes, dict[str, str]]:
    """Perform one request against the trusted edge and return status/body/headers."""
    import tempfile

    with tempfile.TemporaryDirectory() as directory:
        body_path = Path(directory) / "body"
        head_path = Path(directory) / "head"
        command = [
            "curl", "-sS", "--max-time", str(timeout),
            "--resolve", f"{HOST}:{PORT}:127.0.0.1", "--cacert", str(CA),
            "-X", method, "-o", str(body_path), "-D", str(head_path), "-w", "%{http_code}",
        ]
        if content_type:
            command += ["-H", f"content-type: {content_type}"]
        if token:
            command += ["-H", f"authorization: Bearer {token}"]
        for key, value in (headers or {}).items():
            command += ["-H", f"{key}: {value}"]
        if body is not None:
            command += ["--data-binary", "@-"]
        command.append(f"{ORIGIN}{path}")
        completed = subprocess.run(command, input=body, capture_output=True, check=False, timeout=timeout + 10)
        status = int(completed.stdout or 0)
        payload = body_path.read_bytes() if body_path.exists() else b""
        header_lines: dict[str, str] = {}
        if head_path.exists():
            blocks = head_path.read_text("latin-1").split("\r\n\r\n")
            for line in blocks[-1].split("\r\n")[1:]:
                if ":" in line:
                    key, value = line.split(":", 1)
                    header_lines[key.strip().lower()] = value.strip()
        if output is not None:
            output.parent.mkdir(parents=True, exist_ok=True)
            output.write_bytes(payload)
        return status, payload, header_lines


def http_json(path: str, **kwargs) -> tuple[int, dict | list]:
    status, payload, _ = curl_raw(path, **kwargs)
    try:
        return status, json.loads(payload or b"null")
    except json.JSONDecodeError:
        return status, {"_raw": payload[:400].decode("latin-1", "replace")}


def read_env() -> dict[str, str]:
    values = {}
    for line in ENV_FILE.read_text().splitlines():
        if "=" in line and not line.startswith("#"):
            key, value = line.split("=", 1)
            values[key] = value
    return values


def stage_http() -> None:
    print("\n==> HTTPS edge, API readiness and contract")
    status, body = http_json("/healthz")
    record(status == 200 and body.get("status") == "ok", "liveness responds", f"HTTP {status} {body.get('version')}")
    status, body = http_json("/readyz")
    checks = body.get("checks", {}) if isinstance(body, dict) else {}
    record(status == 200 and checks.get("storage") == "ok", "readiness reports storage ok",
           f"HTTP {status} database={checks.get('database')} storage={checks.get('storage')}")

    status, payload, _ = curl_raw("/api/v1/openapi.json")
    import hashlib
    digest = hashlib.sha256(payload).hexdigest()
    document = json.loads(payload)
    record(status == 200 and document["info"]["version"] == "1.1.0", "served contract is 1.1.0",
           f"HTTP {status} version={document['info']['version']}")
    record(digest == EXPECTED_CONTRACT_SHA, "served contract bytes match the pinned artifact",
           f"{digest[:12]}…")

    for path, name in (("/admin/", "Admin UI document"), ("/auth/login", "Auth UI sign-in document")):
        status, payload, _ = curl_raw(path)
        record(status == 200 and b"<div id=\"root\">" in payload, name, f"HTTP {status}")

    status, _, _ = curl_raw("/api/v1/artists")
    record(status == 401, "unauthenticated catalog access is refused", f"HTTP {status}")

    import re
    _, page, _ = curl_raw("/admin/")
    match = re.search(rb"/admin/assets/[^\"']+\.js", page)
    asset = match.group(0).decode() if match else ""
    status = 0
    if asset:
        status, _, _ = curl_raw(asset)
    record(status == 200, "Admin UI hashed asset is served", f"{asset} -> HTTP {status}")


def stage_bootstrap() -> str:
    print("\n==> Administrator bootstrap and browser authentication")
    values = read_env()
    admin_url = (f"postgres://melodee:{values['MELODEE_DB_PASSWORD']}"
                 "@postgres:5432/melodee")
    completed = compose("run", "--rm", "-e", f"MELODEE_DATABASE_URL={admin_url}",
                        "api", "bootstrap", "--reset", "--name", "Administrator",
                        check=False)
    output = completed.stdout + completed.stderr
    if completed.returncode != 0:
        fail("bootstrap could not be re-opened. A previously enrolled passkey may still exist; run "
             "`./scripts/dev reset --yes` for a clean installation.\n" + output[-600:])
    import re
    match = re.search(r'"code":"([0-9a-f]{64})"', output)
    if not match:
        fail("bootstrap did not print a challenge code")
    return match.group(1)


def stage_browser(code: str) -> str:
    node = subprocess.run(
        ["node", str(ROOT / "scripts/dev_browser.mjs")],
        capture_output=True, text=True, check=False,
        env={
            **os.environ,
            "DEV_ORIGIN": ORIGIN,
            "DEV_MAILPIT": f"http://127.0.0.1:{MAILPIT_PORT}",
            "DEV_BOOTSTRAP_CODE": code,
            "DEV_EVIDENCE_DIR": os.environ.get("MELODEE_DEV_EVIDENCE_DIR") or str(DEV / "evidence"),
            "NODE_PATH": str(ROOT / "website/node_modules"),
            "DEV_PLAYWRIGHT_DIR": str(ROOT / "website"),
        },
        cwd=str(ROOT / "website"),
    )
    if node.returncode != 0 and not node.stdout.strip():
        fail(f"browser verification crashed: {node.stderr[-800:]}")
    line = node.stdout.strip().splitlines()[-1] if node.stdout.strip() else "{}"
    try:
        result = json.loads(line)
    except json.JSONDecodeError:
        fail(f"browser verification returned no JSON: {node.stdout[-400:]} {node.stderr[-400:]}")
    for check in result.get("checks", []):
        record(bool(check.get("ok")), check.get("name", "browser check"), check.get("detail", ""))
    token = result.get("token")
    if not token:
        fail("the browser flow did not issue an automation token")
    session = result.get("sessionToken")
    if not session:
        fail("the browser flow did not expose the interactive session for admin checks")
    token_path = Path(os.environ.get("MELODEE_DEV_CLI_WORK") or DEV / "cli-work") / "token"
    token_path.parent.mkdir(parents=True, exist_ok=True)
    token_path.write_text(token + "\n")
    token_path.chmod(0o600)
    return token, session


def cli(*args: str, timeout: int = 120) -> subprocess.CompletedProcess[str]:
    return compose("--profile", "tools", "run", "--rm", "cli",
                   "--server", ORIGIN, "--token-file", "/workspace/token", "-o", "json", *args,
                   check=False)


def stage_cli(token: str) -> None:
    print("\n==> Bundled CLI against the same origin")
    result = cli("status")
    ok = result.returncode == 0
    detail = "exit 0" if ok else (result.stdout + result.stderr)[-300:]
    record(ok, "CLI authenticates with the issued token", detail)

    result = cli("server", "capabilities")
    record(result.returncode == 0, "CLI negotiates the API contract", f"exit {result.returncode}")

    result = cli("track", "list", "--limit", "1")
    listed = result.returncode == 0 and bool(result.stdout.strip())
    record(listed, "CLI reads catalog data with the issued automation token",
           f"exit {result.returncode} bytes={len(result.stdout.strip())}")


def volumes(token: str) -> list[dict]:
    status, body = http_json("/api/v1/admin/storage/volumes", token=token)
    if status != 200:
        fail(f"storage volume listing failed: HTTP {status} {body}")
    return body if isinstance(body, list) else body.get("items", body.get("volumes", []))


def fixtures_dir() -> Path:
    return Path(os.environ.get("MELODEE_DEV_FIXTURES") or DEV / "data/library/inbound/fixtures")


def ingest(token: str, volume: str, source: str) -> int:
    status, body = http_json(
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
    if status != 202:
        fail(f"ingest could not be queued for {source}: HTTP {status} {body}")
    job = body.get("jobId") or body.get("job", {}).get("id")
    if not job:
        fail(f"ingest response has no job identifier: {body}")
    return str(job)


def wait_job(token: str, job_id: str, timeout: int = 300) -> dict:
    deadline = time.time() + timeout
    last: dict = {}
    while time.time() < deadline:
        status, body = http_json(f"/api/v1/admin/jobs/{job_id}", token=token)
        last = body if isinstance(body, dict) else {}
        if isinstance(last.get("job"), dict):
            last = {**last, **last["job"]}
        state = str(last.get("state", "")).lower()
        if state in {"completed", "succeeded", "failed", "cancelled", "canceled"}:
            return last
        time.sleep(2)
    fail(f"job {job_id} did not finish within {timeout}s (last state {last.get('state')})")


def catalog_counts(token: str) -> tuple[int, int, int]:
    def count(path: str) -> int:
        status, body = http_json(path, token=token)
        if status != 200:
            fail(f"{path} returned HTTP {status}: {body}")
        if isinstance(body, list):
            return len(body)
        for key in ("items", "artists", "releases", "tracks", "results"):
            if isinstance(body.get(key), list):
                return len(body[key])
        return int(body.get("total", body.get("count", 0)))
    return count("/api/v1/artists"), count("/api/v1/releases"), count("/api/v1/tracks")


def stage_ingest(token: str, admin: str) -> None:
    print("\n==> Ingest, catalog, search, artwork and streaming")
    volume_list = volumes(admin)
    if not volume_list:
        fail("no storage volume is registered")
    volume = volume_list[0]
    volume_id = volume.get("publicId") or volume.get("id")

    root = fixtures_dir()
    albums = sorted(path.name for path in root.iterdir() if path.is_dir() and path.name != "duplicates")
    if not albums:
        fail("no fixtures found; run `./scripts/dev fixtures` first")
    jobs = [ingest(admin, volume_id, f"fixtures/{album}") for album in albums]
    for job_id in jobs:
        state = wait_job(admin, job_id)
        record(str(state.get("state", "")).lower() in {"completed", "succeeded"},
               f"ingest job {job_id} completed", f"state={state.get('state')}")

    artists, releases, tracks = catalog_counts(token)
    record(artists >= 2 and releases >= 2 and tracks >= 6, "catalog contains the ingested fixtures",
           f"artists={artists} releases={releases} tracks={tracks}")

    status, body = http_json("/api/v1/search?q=Aurora", token=token)
    record(status == 200 and bool(body), "catalog search returns results", f"HTTP {status}")

    http_json("/api/v1/artists", token=token)
    status, releases_body = http_json("/api/v1/releases", token=token)
    release_list = releases_body if isinstance(releases_body, list) else releases_body.get("items", [])
    if not release_list:
        fail("no releases available for artwork and streaming checks")
    release_id = release_list[0].get("id")

    # Artwork upload and derivative retrieval.
    png = DEV / "fixtures/cover.png"
    subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi",
                    "-i", "color=c=0x24507a:s=800x600:d=1", "-frames:v", "1", str(png)], check=True)
    status, body = http_json(f"/api/v1/admin/artworks/release/{release_id}", method="POST",
                             token=admin, content_type="image/png", body=png.read_bytes())
    record(status == 201 and body.get("revision") == 1, "release artwork stored",
           f"HTTP {status} revision={body.get('revision')}")
    base_path = body.get("basePath") if isinstance(body, dict) else None
    if base_path:
        target = DEV / "fixtures/artwork-derivative.jpg"
        status, _, headers = curl_raw(f"{base_path}/250", output=target)
        record(status == 200 and target.stat().st_size > 0, "artwork derivative retrieved",
               f"HTTP {status} {target.stat().st_size} bytes {headers.get('content-type', '')}")

    # Range request against a real stored asset.
    status, tracks_body = http_json("/api/v1/tracks", token=token)
    track_list = tracks_body if isinstance(tracks_body, list) else tracks_body.get("items", [])
    if not track_list:
        fail("no tracks available for streaming checks")
    track_id = track_list[0].get("id")
    status, payload, headers = curl_raw(f"/api/v1/tracks/{track_id}/stream",
                                        token=token,
                                        headers={"range": "bytes=0-1023"})
    record(status == 206 and len(payload) == 1024,
           "track streaming honours a byte range",
           f"HTTP {status} bytes={len(payload)} content-range={headers.get('content-range', '')}")

    # Repeat ingestion of byte-identical files must not duplicate the catalog.
    duplicate_job = ingest(admin, volume_id, "fixtures/duplicates/Northern Signals copy")
    wait_job(admin, duplicate_job)
    artists_after, releases_after, tracks_after = catalog_counts(token)
    record((artists_after, releases_after, tracks_after) == (artists, releases, tracks),
           "duplicate ingestion does not duplicate the catalog",
           f"before={(artists, releases, tracks)} after={(artists_after, releases_after, tracks_after)}")

    result = cli("search", "Aurora")
    record(result.returncode == 0 and "Aurora" in result.stdout, "CLI search reads the ingested catalog",
           f"exit {result.returncode}")


def stage_auto_ingest(token: str, admin: str) -> None:
    print("\n==> Automatic ingestion (drop a folder, submit no job)")
    volume_list = volumes(admin)
    if not volume_list:
        fail("no storage volume is registered")
    status, body = http_json("/api/v1/admin/job-schedules", token=admin)
    if status != 200:
        fail(f"job schedule listing failed: HTTP {status} {body}")
    schedules = body if isinstance(body, list) else body.get("items", body.get("schedules", []))
    watcher = next((item for item in schedules if item.get("kind") == "auto_ingest"), None)
    record(watcher is not None, "auto-ingest watcher is installed for the active volume",
           f"schedules={len(schedules)}")
    if watcher is None:
        return

    # Drop a genuinely new release (unique tags) under the reserved inbound drop
    # directory. No job is submitted; the watcher must discover and ingest it.
    stamp = int(time.time())
    album = f"Auto Verify {stamp}"
    artist = f"Drop Artist {stamp}"
    source = next((path for path in fixtures_dir().iterdir()
                   if path.is_dir() and path.name != "duplicates"), None)
    if source is None:
        fail("no fixture album available for the automatic ingestion drop")
    drop = DEV / "data/library/inbound/incoming" / f"{artist} - {album}"
    drop.mkdir(parents=True, exist_ok=True)
    # group-writable so the container's storage group can consume what we drop
    os.chmod(drop, 0o2775)
    tracks = sorted(source.glob("*.mp3"))
    if not tracks:
        fail("fixture album has no audio to re-tag for the automatic ingestion drop")
    for index, track in enumerate(tracks, start=1):
        subprocess.run(
            ["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-i", str(track),
             "-map", "0:a", "-metadata", f"album={album}", "-metadata", f"artist={artist}",
             "-metadata", f"album_artist={artist}", "-metadata", f"track={index}",
             "-c", "copy", str(drop / f"{index:02d} - {album}.mp3")],
            check=True,
        )

    deadline = time.time() + 300
    found = False
    while time.time() < deadline:
        status, body = http_json(f"/api/v1/search?q={quote(artist)}", token=admin)
        found = status == 200 and artist in json.dumps(body)
        if found:
            break
        time.sleep(5)
    record(found, "dropped release ingested automatically without a submitted job",
           f"album={album!r} watcher_interval=60s timeout=300s")
    if found:
        # Give the ingest fan-out a moment to settle, then confirm the dropped
        # release landed exactly once. The invariant is scoped to the dropped
        # title: concurrent operator/agent drops into the same watched folder
        # are legitimate traffic and must not fail verification, while a
        # double-ingest of THIS album still would.
        time.sleep(10)
        status, body = http_json(f"/api/v1/search?q={quote(album)}", token=admin)

        def titles(node):
            if isinstance(node, dict):
                value = node.get("title")
                if isinstance(value, str):
                    yield value
                for child in node.values():
                    yield from titles(child)
            elif isinstance(node, list):
                for child in node:
                    yield from titles(child)

        matches = sum(1 for title in titles(body) if title == album)
        record(status == 200 and matches == 1,
               "automatic ingestion added the dropped release exactly once",
               f"album={album!r} title_matches={matches}")


def stage_mailpit() -> None:
    print("\n==> Development mail relay")
    completed = subprocess.run(
        ["curl", "-sS", "--max-time", "10", f"http://127.0.0.1:{MAILPIT_PORT}/api/v1/info"],
        capture_output=True, text=True, check=False,
    )
    record(completed.returncode == 0 and "Version" in completed.stdout,
           "Mailpit is reachable for magic-link testing",
           completed.stdout[:80].strip() if completed.returncode == 0 else completed.stderr[:80])


def stage_persistence(token: str) -> None:
    """Ordinary stop/start must preserve database, media and protected objects."""
    print("\n==> Persistence across an ordinary stop/start")
    before_artists, before_releases, before_tracks = catalog_counts(token)
    compose("stop", "--timeout", "30")
    compose("start")
    deadline = time.time() + 180
    ready = False
    while time.time() < deadline:
        status, body = http_json("/readyz")
        checks = body.get("checks", {}) if isinstance(body, dict) else {}
        if status == 200 and checks.get("storage") == "ok":
            ready = True
            break
        time.sleep(3)
    record(ready, "stack returns to readiness after stop/start", f"ready={ready}")
    after_artists, after_releases, after_tracks = catalog_counts(token)
    record((after_artists, after_releases, after_tracks) == (before_artists, before_releases, before_tracks),
           "catalog survives the restart",
           f"before={(before_artists, before_releases, before_tracks)} after={(after_artists, after_releases, after_tracks)}")
    status, tracks_body = http_json("/api/v1/tracks", token=token)
    tracks = tracks_body if isinstance(tracks_body, list) else tracks_body.get("items", [])
    status, payload, headers = curl_raw(f"/api/v1/tracks/{tracks[0]['id']}/stream", token=token,
                                        headers={"range": "bytes=0-511"})
    record(status == 206 and len(payload) == 512, "stored media still streams after the restart",
           f"HTTP {status} bytes={len(payload)}")


def ensure_fixtures() -> None:
    """Guarantee the synthetic fixtures the ingest stages read.

    `dev reset` wipes the generated fixtures, and the ingest stages run after
    the bootstrap stage has already consumed the un-bootstrapped state. A
    missing fixtures folder must therefore never fail verification half-way:
    generate it up front when absent.
    """
    root = fixtures_dir()
    if root.is_dir() and any(path.is_dir() for path in root.iterdir()):
        return
    print("\n==> Generating missing synthetic fixtures")
    subprocess.run([sys.executable, str(ROOT / "scripts" / "dev_fixtures.py"),
                    "--out", str(root)], check=True)


def main() -> int:
    if not CA.exists():
        fail("development CA is missing; run ./scripts/dev configure")
    print("Melodee local development verification")
    print(f"Origin: {ORIGIN}")
    ensure_fixtures()
    stage_http()
    code = stage_bootstrap()
    token, session = stage_browser(code)
    stage_cli(token)
    stage_ingest(token, session)
    stage_auto_ingest(token, session)
    stage_mailpit()
    stage_persistence(token)
    session_path = Path(os.environ.get("MELODEE_DEV_CLI_WORK") or DEV / "cli-work") / "session"
    session_path.parent.mkdir(parents=True, exist_ok=True)
    session_path.write_text(session + "\n")
    session_path.chmod(0o600)
    record("interactive session retained for real-browser qualification", True,
           "private file under the disposable CLI work directory")
    summary()
    failed = [item for item in RESULTS if not item[0]]
    if failed:
        return 1
    print("\nPASS: the local development stack is working end to end")
    return 0


if __name__ == "__main__":
    sys.exit(main())
