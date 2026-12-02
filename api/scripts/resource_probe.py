#!/usr/bin/env python3
"""Separate-process API resource probe (E2).

Starts the real melodee-api binary against a disposable database, bootstraps an
operator session, seeds synthetic listener state, runs a bounded mixed HTTP
workload and samples the server process (/proc) and its PostgreSQL backends.
This measures the server process, not the harness (unlike the embedded
benchmarks). It never touches production data and requires a melodee_test* URL.
"""

from __future__ import annotations

import json
import os
import re
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BIN = Path(os.environ.get("MELODEE_BIN", ROOT / "target/release/melodee-api"))
BASE = os.environ.get("MELODEE_TEST_DATABASE_URL")
if not BASE:
    sys.exit("MELODEE_TEST_DATABASE_URL must point at a disposable melodee_test* database")
if not BIN.exists():
    sys.exit(f"missing binary {BIN}; run `cargo build --release --locked --bin melodee-api`")
if not urllib.parse.urlparse(BASE).path.lstrip("/").startswith("melodee_test"):
    sys.exit("refusing a non-disposable database URL")

DURATION = int(os.environ.get("MELODEE_PROBE_SECONDS", "30"))
CONCURRENCY = int(os.environ.get("MELODEE_PROBE_CONCURRENCY", "8"))
SEED_TRACKS = int(os.environ.get("MELODEE_PROBE_TRACKS", "40000"))


def psql(url: str, sql: str, *, quiet: bool = True) -> str:
    result = subprocess.run(
        ["psql", url, "-v", "ON_ERROR_STOP=1", "-Atq", "-c", sql],
        check=True,
        capture_output=True,
        text=True,
    )
    return result.stdout.strip()


def create_database() -> tuple[str, str]:
    parsed = urllib.parse.urlparse(BASE)
    name = f"melodee_test_probe_{os.getpid()}_{uuid.uuid4().hex[:8]}"
    admin_url = urllib.parse.urlunparse(parsed._replace(path="/postgres"))
    psql(admin_url, f'CREATE DATABASE "{name}"')
    target = urllib.parse.urlunparse(parsed._replace(path=f"/{name}"))
    return admin_url, target


def free_port() -> int:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def seed(url: str, account_id: str) -> None:
    releases = max(1, SEED_TRACKS // 5000)
    psql(
        url,
        f"""
        INSERT INTO account (public_id, display_name)
        VALUES ('{account_id}', 'Probe Account') ON CONFLICT DO NOTHING;
        INSERT INTO artist (public_id, kind, display_name, name_key)
        SELECT gen_random_uuid(), 'group', 'Probe Artist ' || g, 'probe artist ' || g
        FROM generate_series(1, {max(1, releases // 4)}) g;
        INSERT INTO release
        (public_id, title, title_key, release_kind, classification, main_artist_id,
         original_year, year_precision)
        SELECT gen_random_uuid(), 'Probe Release ' || g, 'probe release ' || g,
               'real', 'studio', ((g - 1) % {max(1, releases // 4)}) + 1, 2024, 'year'
        FROM generate_series(1, {releases}) g;
        INSERT INTO track (public_id, title, title_key)
        SELECT gen_random_uuid(), 'Probe Track ' || g, 'probe track ' || g
        FROM generate_series(1, {SEED_TRACKS}) g;
        WITH t AS (SELECT id, row_number() OVER (ORDER BY id) rn FROM track),
             r AS (SELECT id, row_number() OVER (ORDER BY id) rn FROM release)
        INSERT INTO release_membership
        (public_id, release_id, track_id, disc_number, position)
        SELECT gen_random_uuid(), r.id, t.id, 1, ((t.rn - 1) % 5000)::smallint + 1
        FROM t JOIN r ON r.rn = ((t.rn - 1) / 5000) + 1;
        INSERT INTO track_favorite (account_id, track_id, source)
        SELECT a.id, t.id, 'probe' FROM account a,
          (SELECT id, row_number() OVER (ORDER BY id) rn FROM track) t
        WHERE a.public_id = '{account_id}' AND t.rn % 10 = 1;
        INSERT INTO listening_event
        (public_id, listener_namespace, listener_id, event_namespace, event_value,
         track_id, occurred_at, played_ms, playback_source, completion_status,
         qualification, policy_revision)
        SELECT gen_random_uuid(), 'account', '{account_id}', 'probe', 'event-' || t.rn,
               t.id, now() - make_interval(days => (t.rn % 90)::int), 30000,
               'native_api', 'completed', 'qualified', 1
        FROM (SELECT id, row_number() OVER (ORDER BY id) rn FROM track) t
        WHERE t.rn % 2 = 0;
        """,
    )


def request(
    base: str, token: str, method: str, path: str, body: dict | None = None
) -> tuple[bool, float]:
    start = time.monotonic()
    data = None if body is None else json.dumps(body).encode()
    req = urllib.request.Request(
        base + path,
        data=data,
        method=method,
        headers={
            "authorization": f"Bearer {token}",
            "content-type": "application/json",
        },
    )
    try:
        with urllib.request.urlopen(req, timeout=30) as response:
            payload = response.read()
        if path.endswith("/user-state/export"):
            document = json.loads(payload)
            if not isinstance(document.get("document"), dict):
                raise ValueError("export document missing")
            if len(document.get("digest", "")) != 64:
                raise ValueError("export digest invalid")
        ok = True
    except (urllib.error.URLError, TimeoutError, OSError):
        ok = False
    return ok, (time.monotonic() - start) * 1000


def proc(pid: int, key: str) -> int | None:
    try:
        for line in Path(f"/proc/{pid}/status").read_text().splitlines():
            if line.startswith(key):
                return int(line.split()[1])
    except OSError:
        return None
    return None


def pss(pid: int) -> int | None:
    try:
        for line in Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines():
            if line.startswith("Pss:"):
                return int(line.split()[1])
    except OSError:
        return None
    return None


def cpu_ticks(pid: int) -> int:
    fields = Path(f"/proc/{pid}/stat").read_text().split()
    return int(fields[13]) + int(fields[14])


def fd_count(pid: int) -> int:
    try:
        return len(list(Path(f"/proc/{pid}/fd").iterdir()))
    except OSError:
        return 0


def main() -> None:
    admin_url, target = create_database()
    port = free_port()
    base = f"http://127.0.0.1:{port}"
    env = {
        **os.environ,
        "MELODEE_DATABASE_URL": target,
        "MELODEE_HTTP_BIND": f"127.0.0.1:{port}",
        "MELODEE_PUBLIC_BASE_URL": base,
        "MELODEE_LOG_FORMAT": "json",
        "RUST_LOG": "warn",
    }
    try:
        subprocess.run([str(BIN), "migrate"], env=env, check=True, capture_output=True)
        bootstrap = subprocess.run(
            [str(BIN), "bootstrap", "--name", "Probe Administrator"],
            env=env,
            check=True,
            capture_output=True,
            text=True,
        )
        match = re.search(r"\b([0-9a-f]{64})\b", bootstrap.stdout + bootstrap.stderr)
        if not match:
            raise RuntimeError("bootstrap challenge was not printed")
        code = match.group(1)
        log_name = tempfile.mkstemp(prefix="melodee-probe-")[1]
        log = open(log_name, "wb")  # noqa: SIM115 - closed in finally
        server = subprocess.Popen(
            [str(BIN)],
            env=env,
            stdout=log,
            stderr=subprocess.STDOUT,
        )
        try:
            for _ in range(120):
                try:
                    urllib.request.urlopen(base + "/healthz", timeout=1).read()
                    break
                except OSError:
                    time.sleep(0.25)
            else:
                raise RuntimeError("server did not become live")
            body = json.dumps({"code": code}).encode()
            req = urllib.request.Request(
                base + "/api/v1/auth/bootstrap",
                data=body,
                method="POST",
                headers={"content-type": "application/json"},
            )
            with urllib.request.urlopen(req, timeout=10) as response:
                token = json.loads(response.read())["token"]
            account_id = psql(
                target, "SELECT public_id FROM account ORDER BY id LIMIT 1"
            )
            seed(target, account_id)
            psql(target, "ANALYZE")
            paths = [
                ("GET", "/api/v1/search?q=Probe%20Track&limit=25", None),
                (
                    "POST",
                    "/api/v1/mql/execute",
                    {"query": "preference.favorite = true", "limit": 50},
                ),
                ("GET", "/api/v1/history?limit=50", None),
                ("GET", "/api/v1/stats/listening?timezone=UTC&limit=25", None),
                ("GET", "/api/v1/playlists?limit=25", None),
                ("GET", "/api/v1/user-state/export", None),
            ]
            start_cpu = cpu_ticks(server.pid)
            started = time.monotonic()
            samples: list[dict] = []
            outcomes: list[tuple[bool, float]] = []
            by_path: dict[str, list[float]] = {}
            total_requests = max(DURATION * 250, 100)
            schedule = []
            for index in range(total_requests):
                # Exercise export sparingly: it returns the whole account document.
                if index % 250 == 249:
                    schedule.append(("GET", "/api/v1/user-state/export", None))
                else:
                    schedule.append(paths[index % 5])
            with ThreadPoolExecutor(max_workers=CONCURRENCY) as pool:
                futures = {
                    pool.submit(request, base, token, *entry): entry[1]
                    for entry in schedule
                }
                for future in as_completed(futures):
                    path = futures[future]
                    outcome = future.result()
                    outcomes.append(outcome)
                    by_path.setdefault(path, []).append(
                        outcome[1] if outcome[0] else float("inf")
                    )
                    elapsed_now = time.monotonic() - started
                    if not samples or elapsed_now - samples[-1]["second"] >= 1.0:
                        samples.append(
                            {
                                "second": round(elapsed_now, 1),
                                "rssKb": proc(server.pid, "VmRSS:"),
                                "hwmKb": proc(server.pid, "VmHWM:"),
                                "pssKb": pss(server.pid),
                                "threads": proc(server.pid, "Threads:"),
                                "fds": fd_count(server.pid),
                            }
                        )
            elapsed = time.monotonic() - started
            end_cpu = cpu_ticks(server.pid)
            hz = os.sysconf("SC_CLK_TCK")
            cpu_percent = (end_cpu - start_cpu) / hz / elapsed * 100
            database_name = target.rsplit("/", 1)[-1]
            connections = int(
                psql(
                    admin_url,
                    "SELECT count(*) FROM pg_stat_activity "
                    f"WHERE datname = '{database_name}'",
                )
            )
            children = subprocess.run(
                ["pgrep", "-P", str(server.pid)],
                capture_output=True,
                text=True,
                check=False,
            ).stdout.split()
            rss = [s["rssKb"] for s in samples if s["rssKb"]]
            pss_values = [s["pssKb"] for s in samples if s["pssKb"]]
            failures = sum(1 for ok, _ in outcomes if not ok)
            latencies = sorted(ms for _, ms in outcomes)
            def pct_of(values: list[float], fraction: float) -> float:
                finite = sorted(value for value in values if value != float("inf"))
                if not finite:
                    return 0.0
                return finite[round((len(finite) - 1) * fraction)]
            def pct(fraction: float) -> float:
                return pct_of(latencies, fraction)
            report = {
                "scope": "separate_process_api_resource_probe",
                "tracks": SEED_TRACKS,
                "durationSeconds": round(elapsed, 1),
                "concurrency": CONCURRENCY,
                "requests": len(outcomes),
                "failures": failures,
                "p50Ms": round(pct(0.50), 1),
                "p95Ms": round(pct(0.95), 1),
                "p99Ms": round(pct(0.99), 1),
                "byPath": {
                    path: {
                        "requests": len(values),
                        "failures": sum(1 for value in values if value == float("inf")),
                        "p50Ms": round(pct_of(values, 0.50), 1),
                        "p95Ms": round(pct_of(values, 0.95), 1),
                        "p99Ms": round(pct_of(values, 0.99), 1),
                    }
                    for path, values in sorted(by_path.items())
                },
                "serverRssStartKb": rss[0] if rss else None,
                "serverRssMaxKb": max(rss) if rss else None,
                "serverPssMaxKb": max(pss_values) if pss_values else None,
                "serverHwmKb": max((s["hwmKb"] or 0) for s in samples),
                "serverFdMax": max((s["fds"] for s in samples), default=0),
                "serverThreadsMax": max((s["threads"] or 0) for s in samples),
                "serverCpuPercentOneCore": round(cpu_percent, 1),
                "postgresConnectionsAtEnd": connections,
                "childProcessesAtEnd": len(children),
                "samples": samples,
                "note": (
            "Server RSS/PSS only; the harness is a separate process and is not "
            "included."
        ),
            }
            print(json.dumps(report))
            checks = {
                "noFailures": failures == 0,
                "rssUnder512MiB": (max(rss) if rss else 0) < 512 * 1024,
                "fdsUnder1024": report["serverFdMax"] < 1024,
                "threadsUnder256": report["serverThreadsMax"] < 256,
                "noChildLeak": report["childProcessesAtEnd"] == 0,
            }
            if not all(checks.values()):
                sys.exit(json.dumps({"checks": checks}))
        finally:
            server.terminate()
            try:
                server.wait(timeout=20)
            except subprocess.TimeoutExpired:
                server.kill()
            log.close()
            Path(log_name).unlink(missing_ok=True)
    finally:
        psql(admin_url, f'DROP DATABASE IF EXISTS "{target.rsplit("/", 1)[-1]}" WITH (FORCE)')


if __name__ == "__main__":
    main()
