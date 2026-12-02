#!/usr/bin/env python3
"""Bounded-resource check for a large streamed C6 CSV report.

Uses a loopback fixture server only; no database, production API or credential is
involved. Records startup latency, report throughput and peak child RSS.
"""
import json
import os
import re
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BINARY = ROOT / "target/debug/melodee"
REPORT = ROOT / "design/evidence/C6-PERF.json"
ROWS = 600_000


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_GET(self):  # noqa: N802 - BaseHTTPRequestHandler API
        if not self.path.startswith("/api/v1/admin/reports/catalog"):
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Type", "text/csv; charset=utf-8")
        self.send_header("Connection", "close")
        self.end_headers()
        try:
            self.wfile.write(b"metric,key,value\n")
            for index in range(ROWS):
                self.wfile.write(f"tracks,row-{index},{index}\n".encode())
        except (BrokenPipeError, ConnectionResetError):
            pass

    def log_message(self, _format, *_args):
        pass


def main():
    if not BINARY.is_file():
        print("build target/debug/melodee first", file=sys.stderr)
        return 1
    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    base = f"http://127.0.0.1:{server.server_address[1]}"
    env = {key: value for key, value in os.environ.items() if not key.startswith("MELODEE_")}
    env["MELODEE_AUTOMATION_TOKEN"] = "0123456789abcdef0123456789abcdef"

    startup = []
    for _ in range(5):
        started = time.perf_counter()
        subprocess.run([str(BINARY), "--version"], check=True, capture_output=True, env=env)
        startup.append(round(time.perf_counter() - started, 4))

    runs = []
    for _ in range(3):
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / "catalog.csv"
            command = [
                "/usr/bin/time",
                "-v",
                str(BINARY),
                "--server",
                base,
                "-o",
                "csv",
                "admin",
                "reports",
                "catalog",
                "--out",
                str(output),
            ]
            result = subprocess.run(command, env=env, capture_output=True, text=True)
            if result.returncode != 0:
                print(result.stderr, file=sys.stderr)
                return 1
            match = re.search(r"Maximum resident set size \(kbytes\): (\d+)", result.stderr)
            max_rss_kib = int(match.group(1)) if match else None
            elapsed = None
            match = re.search(r"Elapsed \(wall clock\) time.*?: ([0-9:.]+)", result.stderr)
            if match:
                parts = match.group(1).split(":")
                if len(parts) == 2:
                    elapsed = round(float(parts[0]) * 60 + float(parts[1]), 3)
                else:
                    elapsed = round(
                        int(parts[0]) * 3600 + float(parts[1]) * 60 + float(parts[2]), 3
                    )
            lines = sum(1 for _ in output.open("rb"))
            size = output.stat().st_size
            if lines != ROWS + 1:
                print(f"run produced {lines} lines, expected {ROWS + 1}", file=sys.stderr)
                return 1
            runs.append({
                "wall_seconds": elapsed,
                "peak_rss_kib": max_rss_kib,
                "csv_bytes": size,
                "csv_lines": lines,
            })

    server.shutdown()
    server.server_close()
    walls = sorted(item["wall_seconds"] for item in runs)
    rss = sorted(item["peak_rss_kib"] for item in runs)
    report = {
        "result": "PASS",
        "rows": ROWS,
        "csv_bytes": runs[-1]["csv_bytes"],
        "csv_lines": runs[-1]["csv_lines"],
        "wall_seconds": walls[1],
        "wall_seconds_range": [walls[0], walls[-1]],
        "peak_rss_kib": rss[1],
        "peak_rss_kib_range": [rss[0], rss[-1]],
        "runs": runs,
        "startup_seconds": {
            "runs": len(startup),
            "min": min(startup),
            "max": max(startup),
        },
        "fidelity": "loopback fixture; does not qualify real catalog scale",
    }
    REPORT.write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))
    return 0 if lines == ROWS + 1 else 1


if __name__ == "__main__":
    raise SystemExit(main())
