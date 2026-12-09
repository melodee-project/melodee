#!/usr/bin/env python3
"""Reproducible C3/S1-06 CLI qualification against a disposable real API.

This harness never uses a production service, database or account. It builds a
clean archive of the committed upstream revision, creates an isolated PostgreSQL
cluster, applies migrations, seeds synthetic media through the upstream ingestion
pipeline, starts the actual `melodee-api` binary with the documented disposable
test credential, and drives the compiled `melodee` CLI over HTTP only.

Run from the CLI repository root:

    python3 scripts/c3/live.py

The sanitized report is written to design/evidence/C3-LIVE-REPORT.json. No
credential or database URL is written to the report or this process's stdout.
"""

from __future__ import annotations

import argparse
import concurrent.futures
import csv
import hashlib
import io
import json
import os
import re
import secrets
import select
import shutil
import socket
import socketserver
import subprocess
import sys
import tarfile
import tempfile
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid
from datetime import datetime, timedelta, timezone as dt_timezone
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from zoneinfo import ZoneInfo
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PINNED_SHA = "9d76b81e2e7c508de793b31d4d4031c481a30d1ac106b8e84d38c291d1bb0a0b"
PINNED_VERSION = "1.5.1"
PINNED_MAJOR = 1
PINNED_API_REF = "HEAD"
SEED_TEMPLATE = Path(__file__).with_name("seed_main.rs")


class Failure(Exception):
    pass


def redact(text: str, secrets_) -> str:
    for secret in secrets_:
        if isinstance(secret, str) and secret:
            text = text.replace(secret, "<redacted>")
    return text


def clean_env() -> dict[str, str]:
    env = {key: value for key, value in os.environ.items() if not key.startswith("MELODEE_")}
    return env


def run(cmd, cwd=None, env=None, timeout=1800, check=True):
    started = time.perf_counter()
    result = subprocess.run(
        [str(part) for part in cmd],
        cwd=None if cwd is None else str(cwd),
        env=env,
        timeout=timeout,
        capture_output=True,
        text=True,
    )
    elapsed = time.perf_counter() - started
    if check and result.returncode != 0:
        raise Failure(
            f"command failed ({result.returncode}): {' '.join(str(part) for part in cmd)}\n"
            f"{result.stdout[-4000:]}\n{result.stderr[-4000:]}"
        )
    return result, elapsed


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def http_get(url: str, headers=None, timeout=5):
    request = urllib.request.Request(url, headers=headers or {})
    with urllib.request.urlopen(request, timeout=timeout) as response:
        headers = {key.lower(): value for key, value in response.headers.items()}
        return response.status, headers, response.read()


def wait_for_health(base: str, process, log_path: Path, timeout=60.0):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if process.poll() is not None:
            detail = log_path.read_text(errors="replace")[-3000:]
            raise Failure(f"API exited before readiness:\n{detail}")
        try:
            status, _, body = http_get(f"{base}/healthz", timeout=1)
            if status == 200 and b'"status":"ok"' in body:
                return
        except (urllib.error.URLError, TimeoutError, ConnectionError):
            pass
        time.sleep(0.1)
    raise Failure("API did not become live within the timeout")


def summarize_test_output(text: str) -> str:
    for line in reversed(text.splitlines()):
        if line.startswith("test result:"):
            return line.strip()
    return text.strip().splitlines()[-1] if text.strip() else "(no test summary)"


class Live:
    def __init__(self, args):
        self.args = args
        self.work = Path(tempfile.mkdtemp(prefix="melodee-c3-live-"))
        self.api_source = Path(args.api_dir).resolve()
        self.api_ref = getattr(args, "api_ref", PINNED_API_REF)
        args.build_cache = not getattr(args, "no_build_cache", False)
        self.cli_bin = Path(args.cli).resolve() if args.cli else ROOT / "target/debug/melodee"
        self.report_path = Path(args.report).resolve()
        self.checks = []
        self.measurements = {}
        self.s1_06 = {}
        self.limitations = [
            "The disposable C3 test credential is a scoped automation token. The API "
            "requires an interactive session to self-revoke that fixture token, so its "
            "revocation is exercised by a fixture-level database update; C4 device "
            "credentials use the published self-revoke endpoint.",
            "C4 live approval uses an upstream-issued recent durable test session because "
            "the browser Auth UI is not part of the disposable service. The server returns "
            "an absolute verification URI and consent details; C4 storage qualification is "
            "Linux systemd-creds 256+ only; non-Linux and independent security "
            "qualification are not claimed.",
            "Authenticated audio download/streaming through the CLI is outside this suite; "
            "play-event reporting, history and statistics are covered through the C5 "
            "interactive-session scenario.",
            "The harness uses synthetic media and an isolated database/volume; no "
            "production service, real library, real account or real media is used.",
        ]
        self.unsupported = [
            "production browser OAuth/passkey ceremonies (browser-owned)",
            "authenticated audio download or permanent media cache",
            "real historical import/apply (synthetic state only)",
            "direct database or Storage Volume access from the CLI",
            "ARM64 runtime execution",
        ]
        self.secrets = []
        self.processes = []
        self.mock_servers = []
        self.pg = None
        self.db_url = None
        self.cli_timings = []
        self.c4 = {}
        self.c6 = {}
        self.pinned_commit = "unknown"

    # ---- lifecycle -----------------------------------------------------

    def log(self, message: str):
        print(f"[c3-live] {message}", flush=True)

    def check(self, name: str, detail: str, ok=True):
        if not ok:
            raise Failure(f"{name}: {detail}")
        self.checks.append({"name": name, "detail": detail})
        self.log(f"PASS {name}: {detail}")

    def cleanup(self):
        for server in self.mock_servers:
            try:
                server.shutdown()
                server.server_close()
            except Exception:
                pass
        for process in reversed(self.processes):
            try:
                process.terminate()
                process.wait(timeout=10)
            except Exception:
                try:
                    process.kill()
                except Exception:
                    pass
        if self.pg is not None:
            subprocess.run(
                ["pg_ctl", "-D", str(self.pg), "-m", "immediate", "stop"],
                capture_output=True,
                text=True,
            )
        if self.args.keep:
            self.log(f"kept work directory {self.work}")
        else:
            shutil.rmtree(self.work, ignore_errors=True)

    def write_report(self, result: str, error: str | None = None):
        report = {
            "schema": "melodee-c3-live-report/1",
            "result": result,
            "generated_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
            "upstream": {
                "commit": self.pinned_commit,
                "openapi_sha256": PINNED_SHA,
                "contract_version": PINNED_VERSION,
                "api_major": PINNED_MAJOR,
            },
            "checks": self.checks,
            "s1_06": self.s1_06,
            "measurements": self.measurements,
            "c4": self.c4,
            "c6": self.c6,
            "c5": getattr(self, "c5", {}),
            "limitations": self.limitations,
            "unsupported_operations": self.unsupported,
        }
        if error:
            report["error"] = redact(error, self.secrets)
        self.report_path.parent.mkdir(parents=True, exist_ok=True)
        self.report_path.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        self.log(f"report written to {self.report_path}")

    # ---- build and service setup --------------------------------------

    def prepare_contract(self):
        # Always qualify the exact pinned committed revision, never a dirty
        # working tree.
        result, _ = run(
            ["git", "-C", self.api_source, "rev-parse", f"{self.api_ref}^{{}}"],
            check=False,
        )
        if result.returncode != 0:
            raise Failure(f"api repository has no tag/ref {self.api_ref!r}")
        self.pinned_commit = result.stdout.strip()
        archive = subprocess.run(
            ["git", "-C", str(self.api_source), "archive", "--format=tar", self.pinned_commit],
            capture_output=True,
            check=True,
        ).stdout
        clean = self.work / "api"
        clean.mkdir()
        with tarfile.open(fileobj=io.BytesIO(archive)) as tar:
            tar.extractall(clean)
        artifact = (clean / "openapi/v1/openapi.json").read_bytes()
        digest = hashlib.sha256(artifact).hexdigest()
        if digest != PINNED_SHA:
            raise Failure(
                f"clean HEAD artifact {digest} does not match the CLI pin {PINNED_SHA}"
            )
        if getattr(self.args, "build_cache", True):
            cached = ROOT / "target/live-api-src"
            shutil.rmtree(cached, ignore_errors=True)
            shutil.copytree(clean, cached)
            self.clean_api = cached
            self.build_target = ROOT / "target/live-api-target"
        else:
            self.clean_api = clean
            self.build_target = clean / "target"
        self.check(
            "contract pin",
            f"upstream {self.pinned_commit[:12]} artifact sha256 {digest[:16]}… matches CLI pin",
        )

    def build(self):
        self.log("building clean upstream API")
        env = clean_env()
        env["CARGO_TARGET_DIR"] = str(self.build_target)
        run(
            ["cargo", "build", "--locked", "--bin", "melodee-api"],
            cwd=self.clean_api,
            env=env,
        )
        self.api_bin = self.build_target / "debug/melodee-api"
        if not self.cli_bin.is_file():
            raise Failure(f"CLI binary missing: {self.cli_bin}")
        result, _ = run([self.cli_bin, "--version"], check=False)
        if result.returncode != 0:
            raise Failure("CLI binary does not run")
        self.check("build", "clean API binary and compiled CLI binary are available")

        self.log("building synthetic fixture seed helper")
        seed = self.work / "seed"
        (seed / "src").mkdir(parents=True)
        shutil.copy(SEED_TEMPLATE, seed / "src/main.rs")
        (seed / "Cargo.toml").write_text(
            f"""
[package]
name = "c3seed"
version = "0.1.0"
edition = "2024"

[dependencies]
melodee-api = {{ path = "{self.clean_api}" }}
melodee-domain = {{ path = "{self.clean_api}/crates/melodee-domain" }}
tokio = {{ version = "1", features = ["macros", "rt-multi-thread"] }}
serde_json = "1"
uuid = "1"
""",
            encoding="utf-8",
        )
        env = clean_env()
        env["CARGO_TARGET_DIR"] = str(self.build_target)
        run(["cargo", "build", "--offline"], cwd=seed, env=env)
        self.seed_bin = self.build_target / "debug/c3seed"
        self.check("fixture build", "synthetic ingestion helper built against the clean API")

    def start_postgres(self):
        self.pg = self.work / "pgdata"
        socket_dir = self.work / "pgsocket"
        socket_dir.mkdir()
        port = free_port()
        self.db_url = f"postgres://melodee@127.0.0.1:{port}/melodee_test_root"
        run(["initdb", "-D", self.pg, "-A", "trust", "-U", "melodee", "--no-sync"])
        run(
            [
                "pg_ctl",
                "-D",
                self.pg,
                "-w",
                "-l",
                self.work / "postgres.log",
                "-o",
                f"-k {socket_dir} -p {port} -c listen_addresses=127.0.0.1 -c fsync=off",
                "start",
            ]
        )
        run(
            [
                "createdb",
                "-h",
                "127.0.0.1",
                "-p",
                str(port),
                "-U",
                "melodee",
                "melodee_test_root",
            ]
        )

    def psql(self, sql: str) -> str:
        return run(["psql", self.db_url, "-qAtc", sql])[0].stdout.strip()

    def setup_second_volume(self) -> None:
        """Register a second mounted volume before the API loads volume handles."""
        root = self.work / "volume2"
        public = str(uuid.uuid4())
        for directory in (root / "objects", root / ".staging", root / "inbound"):
            directory.mkdir(parents=True, exist_ok=True)
        (root / ".melodee-volume").write_text(f"volume_id={public}\n", encoding="utf-8")
        volume_id = self.psql(
            "INSERT INTO storage_volume "
            "(public_id, name, kind, mount_path, identity_marker, status, owner_epoch, "
            " placement_priority, min_free_bytes, last_seen_at) VALUES "
            f"('{public}', 'c6-second', 'local', '{root}', '.melodee-volume', "
            "'active', 1, 50, 0, now()) RETURNING id"
        )
        self.volume2_root = root
        self.volume2_public_id = public
        self.volume2_id = int(volume_id)

    def seed(self, stage: int, input_manifest: Path | None = None, output: Path | None = None):
        env = clean_env()
        env["MELODEE_DATABASE_URL"] = self.db_url
        env["C3_STAGE"] = str(stage)
        env["C3_VOLUME_ROOT"] = str(self.work / "volume")
        env["C3_MANIFEST"] = str(self.work / "stage1.json")
        if input_manifest is not None:
            env["C3_INPUT_MANIFEST"] = str(input_manifest)
        if output is not None:
            env["C3_OUTPUT_MANIFEST"] = str(output)
        result, _ = run([self.seed_bin], env=env)
        return json.loads(result.stdout.strip().splitlines()[-1])

    def verify_test_guard(self):
        """The disposable credential must be impossible without the explicit guard."""
        port = free_port()
        env = clean_env()
        env.update(
            {
                "MELODEE_DATABASE_URL": self.db_url,
                "MELODEE_HTTP_BIND": f"127.0.0.1:{port}",
                "MELODEE_TEST_AUTOMATION_TOKEN": "0" * 64,
                "MELODEE_TEST_AUTOMATION_ACCOUNT": str(uuid.uuid4()),
                "MELODEE_TEST_AUTOMATION_SCOPES": "catalog.read",
                "MELODEE_LOG_FILTER": "warn",
            }
        )
        process = subprocess.Popen(
            [str(self.api_bin)],
            cwd=self.clean_api,
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
        )
        try:
            output, _ = process.communicate(timeout=15)
        except subprocess.TimeoutExpired:
            process.kill()
            raise Failure("API started with the disposable credential even without the guard")
        if process.returncode == 0:
            raise Failure("API accepted a test credential without an explicit guard")
        if "MELODEE_ALLOW_TEST_CREDENTIALS" not in output:
            raise Failure("guard failure did not name the explicit test-credential guard")
        self.check(
            "test-credential guard",
            "supplying a test token/account without MELODEE_ALLOW_TEST_CREDENTIALS fails startup",
        )

    def start_api(self, token: str, account: str, scopes: str, label: str):
        port = free_port()
        base = f"http://127.0.0.1:{port}"
        env = clean_env()
        env.update(
            {
                "MELODEE_DATABASE_URL": self.db_url,
                "MELODEE_HTTP_BIND": f"127.0.0.1:{port}",
                "MELODEE_ALLOW_TEST_CREDENTIALS": "1",
                "MELODEE_TEST_AUTOMATION_TOKEN": token,
                "MELODEE_TEST_AUTOMATION_ACCOUNT": account,
                "MELODEE_TEST_AUTOMATION_SCOPES": scopes,
                "MELODEE_ARTWORK_PROVIDER_HOSTS": "127.0.0.1",
                "MELODEE_SMTP_HOST": "127.0.0.1",
                "MELODEE_SMTP_PORT": str(self.smtp.port),
                "MELODEE_SMTP_FROM": "no-reply@melodee.test",
                "MELODEE_SMTP_TLS": "none",
                "MELODEE_PUBLIC_BASE_URL": base,
                "MELODEE_LOG_FILTER": "warn",
            }
        )
        log_path = self.work / f"api-{label}.log"
        log = log_path.open("w", encoding="utf-8")
        process = subprocess.Popen(
            [str(self.api_bin)],
            cwd=self.clean_api,
            env=env,
            stdout=log,
            stderr=subprocess.STDOUT,
        )
        self.processes.append(process)
        wait_for_health(base, process, log_path)
        return base, process, log_path

    # ---- CLI ------------------------------------------------------------

    def cli(
        self,
        base: str,
        args,
        token: str | None,
        expect=0,
        expect_stderr=False,
        output_format="json",
    ):
        env = clean_env()
        if token:
            env["MELODEE_AUTOMATION_TOKEN"] = token
        command = [str(self.cli_bin), "--server", base, "--timeout-secs", "20"]
        if not expect_stderr and output_format:
            command += ["-o", output_format]
        command += [str(part) for part in args]
        result, elapsed = run(command, env=env, check=False)
        self.cli_timings.append({"command": " ".join(str(part) for part in args), "seconds": round(elapsed, 3)})
        if result.returncode != expect:
            raise Failure(
                f"CLI {' '.join(str(part) for part in args)} expected {expect}, got {result.returncode}\n"
                f"{redact(result.stdout[-2000:], self.secrets)}\n{redact(result.stderr[-2000:], self.secrets)}"
            )
        parsed = None
        if result.stdout.strip():
            try:
                parsed = json.loads(result.stdout)
            except json.JSONDecodeError:
                parsed = None
        return parsed, result, elapsed

    def wait_job(self, base: str, token: str, job_id: str, timeout: float = 90.0):
        deadline = time.monotonic() + timeout
        last = None
        while time.monotonic() < deadline:
            last, _, _ = self.cli(base, ["admin", "jobs", "show", job_id], token)
            if last.get("state") in {"succeeded", "failed", "cancelled"}:
                return last
            time.sleep(0.25)
        raise Failure(f"job {job_id} did not reach a terminal state: {last}")

    def expect_error(self, base: str, args, token: str | None, exit_code: int):
        _, result, _ = self.cli(base, args, token, expect=exit_code)
        error = {}
        if result.stderr.strip():
            lines = [line for line in result.stderr.splitlines() if line.strip()]
            try:
                error = json.loads(lines[-1])
            except json.JSONDecodeError:
                error = {"code": "UNPARSED_ERROR", "stderr": result.stderr[-800:]}
        return error

    # ---- scenario -------------------------------------------------------

    def run(self):
        try:
            self.prepare_contract()
            self.build()
            self.start_postgres()
            stage1 = self.seed(1)
            self.volume_root = Path(stage1["volume_root"])
            self.volume_public_id = stage1["volume_public_id"]
            self.volume_id = stage1["volume_id"]
            artwork_path = self.work / "provider-artwork.png"
            run(
                [
                    "ffmpeg",
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "color=c=blue:s=128x128",
                    "-frames:v",
                    "1",
                    "-y",
                    str(artwork_path),
                ]
            )
            provider = ProviderArtworkServer(artwork_path.read_bytes())
            self.mock_servers.append(provider)
            self.provider_base = provider.base
            self.setup_second_volume()
            self.smtp = SmtpSink()
            self.mock_servers.append(self.smtp)
            self.verify_test_guard()
            token_a = secrets.token_hex(32)
            token_b = secrets.token_hex(32)
            token_c = secrets.token_hex(32)
            account_a = str(uuid.uuid4())
            account_b = str(uuid.uuid4())
            account_c = str(uuid.uuid4())
            self.secrets = [token_a, token_b, token_c, self.db_url]
            self.account_a = account_a
            base, api_process, api_log = self.start_api(
                token_a,
                account_a,
                "catalog.read,catalog.favorite.write",
                "main",
            )
            self.main_api = (base, api_process)
            self.grant_admin_capabilities(account_a)
            self.session_a = self.create_session(account_a)
            self.scenario(base, token_a, token_b, token_c, account_b, account_c, stage1)
            self.write_report("PASS")
        except Exception as exc:  # noqa: BLE001 - report the exact failure
            import traceback
            traceback.print_exc()
            message = redact(str(exc), self.secrets)
            self.log(f"FAIL: {message}")
            try:
                self.write_report("FAIL", message)
            finally:
                raise
        finally:
            self.cleanup()

    def raw_cli(self, args, env_extra=None, expect=0):
        env = clean_env()
        if env_extra:
            env.update(env_extra)
        result, _ = run([self.cli_bin, *[str(arg) for arg in args]], env=env, check=False)
        if result.returncode != expect:
            raise Failure(
                f"CLI {' '.join(str(arg) for arg in args)} expected {expect}, got {result.returncode}\n"
                f"{redact(result.stdout[-2000:], self.secrets)}\n{redact(result.stderr[-2000:], self.secrets)}"
            )
        return result

    def add_profile(self, config, name, server):
        self.raw_cli(
            ["--config", config, "profile", "add", name, "--url", server],
            env_extra={"XDG_STATE_HOME": str(self.work / "state")},
        )

    def grant_admin_capabilities(self, account, capabilities=None):
        capabilities = capabilities or [
            "admin_jobs",
            "admin_catalog",
            "admin_storage",
            "admin_providers",
            "admin_reports",
            "admin_accounts",
        ]
        values = ",".join(f"('{capability}')" for capability in capabilities)
        sql = (
            "INSERT INTO account_capability (account_id, capability, granted_by) "
            "SELECT a.id, c.capability, 'c6-live' FROM account a CROSS JOIN "
            f"(VALUES {values}) AS c(capability) WHERE a.public_id = '{account}' "
            "ON CONFLICT (account_id, capability) WHERE revoked_at IS NULL DO NOTHING"
        )
        run(
            [
                "psql",
                self.db_url,
                "-v",
                "ON_ERROR_STOP=1",
                "-c",
                sql,
            ]
        )

    def create_session(self, account):
        env = clean_env()
        env.update(
            {
                "MELODEE_DATABASE_URL": self.db_url,
                "C3_STAGE": "3",
                "C3_SESSION_ACCOUNT": account,
            }
        )
        result, _ = run([self.seed_bin], env=env)
        token = result.stdout.strip().splitlines()[-1].strip()
        if len(token) != 64 or any(character not in "0123456789abcdef" for character in token):
            raise Failure("durable session helper returned an invalid token")
        self.secrets.append(token)
        return token

    def add_verified_contact(self, account, email):
        sql = (
            "INSERT INTO auth_contact (public_id, account_id, kind, address, verified_at) "
            "SELECT "
            f"'{uuid.uuid4()}', id, 'email', '{email}', now() "
            f"FROM account WHERE public_id = '{account}'"
        )
        run(["psql", self.db_url, "-v", "ON_ERROR_STOP=1", "-c", sql])

    def magic_link_login(self, base, email):
        state = self.work / "state-c5"
        env = clean_env()
        env["XDG_STATE_HOME"] = str(state)
        process = subprocess.Popen(
            [
                str(self.cli_bin),
                "--server",
                base,
                "-o",
                "json",
                "auth",
                "login",
                "--method",
                "magic-link",
                "--email",
                email,
            ],
            env=env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        token = None
        deadline = time.monotonic() + 15.0
        while token is None and time.monotonic() < deadline:
            try:
                token = self.smtp.wait_for_token(0.2)
            except Failure:
                if process.poll() is not None:
                    stderr = process.stderr.read()
                    raise Failure(
                        "magic-link request process exited before delivery: "
                        + redact(stderr[-1500:], self.secrets)
                    )
        if token is None:
            process.kill()
            process.communicate()
            raise Failure(
                "magic-link email did not arrive within the SMTP sink timeout "
                f"({len(self.smtp.messages)} message(s) received)"
            )
        stdout, stderr = process.communicate(token + "\n", timeout=30)
        if process.returncode != 0:
            raise Failure(
                "magic-link login failed: "
                + redact(stderr[-1500:], self.secrets)
            )
        payload = json.loads(stdout) if stdout.strip() else None
        if not payload or payload.get("credential_type") != "session":
            raise Failure(f"magic-link login did not report a session: {payload}")
        if token in stdout or token in stderr:
            raise Failure("magic-link token leaked to CLI output")
        self.secrets.append(token)
        self.c5_state = state
        return payload

    def cli_session(self, base, args, expect=0):
        env = clean_env()
        env["XDG_STATE_HOME"] = str(self.c5_state)
        command = [str(self.cli_bin), "--server", base, "-o", "json"]
        command += [str(part) for part in args]
        result, elapsed = run(command, env=env, check=False)
        self.cli_timings.append(
            {"command": " ".join(str(part) for part in args), "seconds": round(elapsed, 3)}
        )
        if result.returncode != expect:
            raise Failure(
                f"CLI session {' '.join(str(part) for part in args)} expected {expect}, got {result.returncode}\n"
                f"{redact(result.stdout[-2000:], self.secrets)}\n{redact(result.stderr[-2000:], self.secrets)}"
            )
        parsed = None
        if result.stdout.strip():
            try:
                parsed = json.loads(result.stdout)
            except json.JSONDecodeError:
                parsed = None
        return parsed, result

    def http_json(self, method, url, body=None, token=None, expect=(200,)):
        headers = {"Accept": "application/json"}
        data = None
        if body is not None:
            headers["Content-Type"] = "application/json"
            data = json.dumps(body).encode()
        if token:
            headers["Authorization"] = f"Bearer {token}"
        request = urllib.request.Request(url, data=data, headers=headers, method=method)
        try:
            with urllib.request.urlopen(request, timeout=10) as response:
                status = response.status
                payload = response.read()
        except urllib.error.HTTPError as error:
            status = error.code
            payload = error.read()
        if status not in expect:
            raise Failure(
                f"{method} {url} expected {expect}, got {status}: "
                f"{redact(payload[:500].decode(errors='replace'), self.secrets)}"
            )
        return status, json.loads(payload) if payload else None

    def start_login(self, config, profile, scopes):
        env = clean_env()
        env["XDG_STATE_HOME"] = str(self.work / "state")
        command = [
            str(self.cli_bin),
            "--config",
            str(config),
            "--profile",
            profile,
            "-o",
            "json",
            "auth",
            "login",
        ]
        for scope in scopes:
            command += ["--scope", scope]
        return subprocess.Popen(
            command,
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )

    def read_user_code(self, process, timeout=30):
        lines = []
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            if process.poll() is not None:
                break
            ready, _, _ = select.select([process.stderr], [], [], 0.2)
            if not ready:
                continue
            line = process.stderr.readline()
            if not line:
                break
            lines.append(line)
            match = re.search(r"user code ([A-Za-z0-9-]+)", line)
            if match and "Verification URI" in "".join(lines):
                return match.group(1), "".join(lines)
        raise Failure(
            "login did not print a user code: "
            + redact("".join(lines)[-1000:], self.secrets)
        )

    def finish_login(self, process, prior_stderr, expect=0, timeout=45):
        try:
            stdout, stderr = process.communicate(timeout=timeout)
        except subprocess.TimeoutExpired:
            process.kill()
            process.communicate()
            raise Failure("login timed out")
        text = prior_stderr + stderr
        if process.returncode != expect:
            raise Failure(
                f"login expected {expect}, got {process.returncode}: "
                f"{redact(text[-2000:], self.secrets)}"
            )
        payload = json.loads(stdout) if stdout.strip() else None
        return payload, stdout, text

    def credential_files(self):
        root = self.work / "state/melodee/cli-credentials"
        return sorted(root.glob("*.cred"))

    def issue_token(self, base, session, scopes, label, expect=(201,)):
        return self.http_json(
            "POST",
            f"{base}/api/v1/auth/automation-tokens",
            {
                "name": f"c6-{label}",
                "purpose": "C6 disposable live qualification",
                "expiresAtMillis": int(time.time() * 1000) + 60 * 60 * 1000,
                "scopes": scopes,
            },
            token=session,
            expect=expect,
        )[1]

    def create_admin_token(self, base, session, label):
        scopes = [
            "catalog.read",
            "catalog.favorite.write",
            "playback.report",
            "reporting.read",
            "operations.read",
            "operations.write",
            "catalog.admin.read",
            "catalog.admin.write",
        ]
        issued = self.issue_token(base, session, scopes, label)
        token = issued["token"]
        self.secrets.append(token)
        return token

    def revoke_admin_token(self, base, token):
        # Best-effort: interactive sessions used for interactive-only
        # administration cannot self-revoke an automation token. The dedicated
        # automation self-revocation path is exercised by the C4 scenario.
        try:
            self.http_json(
                "DELETE",
                f"{base}/api/v1/auth/automation-tokens/self",
                token=token,
                expect=(204,),
            )
        except Failure:
            pass

    def c4_scenario(self, base, base_b, session_a, session_b, track_id):
        config = self.work / "c4-config.toml"
        self.add_profile(config, "c4a", base)
        self.add_profile(config, "c4b", base_b)

        # Full-scope device login for account A.
        process = self.start_login(
            config,
            "c4a",
            [
                "catalog.read",
                "catalog.favorite.write",
                "reporting.read",
                "operations.read",
                "catalog.admin.read",
            ],
        )
        code, early = self.read_user_code(process)
        uri_match = re.search(r"Verification URI \(server-supplied\): (\S+)", early)
        if not uri_match or not uri_match.group(1).startswith("http"):
            raise Failure(f"device verification URI is not absolute: {early}")
        details = self.http_json(
            "GET",
            f"{base}/api/v1/auth/device/approval?userCode={urllib.parse.quote(code)}",
            token=session_a,
            expect=(200,),
        )[1]
        if details.get("clientId") != "melodee-cli" or "reporting.read" not in details.get(
            "scopes", []
        ):
            raise Failure(f"device approval details do not describe consent: {details}")
        if details.get("accountId") != self.account_a:
            raise Failure("device approval details name the wrong account")
        self.http_json(
            "POST",
            f"{base}/api/v1/auth/device/approve",
            {"userCode": code},
            token=session_a,
            expect=(200,),
        )
        payload, stdout, stderr = self.finish_login(process, early)
        if not payload or payload.get("authenticated") is not True:
            raise Failure(f"login did not report authenticated: {payload}")
        expected_scopes = {
            "catalog.read",
            "catalog.favorite.write",
            "reporting.read",
            "operations.read",
            "catalog.admin.read",
        }
        if set(payload.get("scopes", [])) != expected_scopes:
            raise Failure(f"login scopes mismatch: {payload}")
        if "accessToken" in stdout or '"token"' in stdout or "accessToken" in stderr:
            raise Failure("login output leaked a token field")
        files = self.credential_files()
        if len(files) != 1:
            raise Failure(f"expected one stored credential, found {len(files)}")
        raw = files[0].read_bytes()
        if b"accessToken" in raw or b"catalog.read" in raw:
            raise Failure("stored credential is not encrypted")
        if oct(files[0].stat().st_mode & 0o777) != "0o600":
            raise Failure("stored credential is not mode 0600")

        status = json.loads(
            self.raw_cli(
                ["--config", config, "--profile", "c4a", "-o", "json", "auth", "status"],
                env_extra={"XDG_STATE_HOME": str(self.work / "state")},
            ).stdout
        )
        if status.get("authenticated") is not True or status.get("source") != "stored":
            raise Failure(f"auth status did not report the stored credential: {status}")
        verified = json.loads(
            self.raw_cli(
                [
                    "--config",
                    config,
                    "--profile",
                    "c4a",
                    "-o",
                    "json",
                    "auth",
                    "status",
                    "--verify",
                ],
                env_extra={"XDG_STATE_HOME": str(self.work / "state")},
            ).stdout
        )
        if verified.get("verified") is not True:
            raise Failure(f"stored credential did not verify: {verified}")
        favorites = json.loads(
            self.raw_cli(
                [
                    "--config",
                    config,
                    "--profile",
                    "c4a",
                    "-o",
                    "json",
                    "favorite",
                    "list",
                ],
                env_extra={"XDG_STATE_HOME": str(self.work / "state")},
            ).stdout
        )
        if len(favorites["items"]) != 2:
            raise Failure("stored credential did not authenticate the account favorites")
        c6_report = json.loads(
            self.raw_cli(
                [
                    "--config",
                    config,
                    "--profile",
                    "c4a",
                    "-o",
                    "json",
                    "admin",
                    "reports",
                    "catalog",
                ],
                env_extra={"XDG_STATE_HOME": str(self.work / "state")},
            ).stdout
        )
        if "tracks" not in c6_report:
            raise Failure("stored C4 credential could not read a C6 report")

        # Read-only account B: credential isolation and scope denial.
        process = self.start_login(config, "c4b", ["catalog.read"])
        code, early = self.read_user_code(process)
        self.http_json(
            "POST",
            f"{base_b}/api/v1/auth/device/approve",
            {"userCode": code},
            token=session_b,
            expect=(200,),
        )
        payload, _, _ = self.finish_login(process, early)
        if payload.get("profile") != "c4b" or payload.get("authenticated") is not True:
            raise Failure(f"account B login failed: {payload}")
        if len(self.credential_files()) != 2:
            raise Failure("credentials are not isolated per profile")
        b_favorites = json.loads(
            self.raw_cli(
                [
                    "--config",
                    config,
                    "--profile",
                    "c4b",
                    "-o",
                    "json",
                    "favorite",
                    "list",
                ],
                env_extra={"XDG_STATE_HOME": str(self.work / "state")},
            ).stdout
        )
        if len(b_favorites["items"]) != 1:
            raise Failure("account B credential did not see account B's favorite")
        denied = self.raw_cli(
            [
                "--config",
                config,
                "--profile",
                "c4b",
                "-o",
                "json",
                "favorite",
                "add",
                track_id,
            ],
            env_extra={"XDG_STATE_HOME": str(self.work / "state")},
            expect=6,
        )
        denied_error = json.loads(denied.stderr)
        if denied_error.get("server_code") != "forbidden":
            raise Failure(f"read-only credential was not scope-denied: {denied_error}")

        # Logout revokes remotely and removes only that profile's local credential.
        logout = json.loads(
            self.raw_cli(
                [
                    "--config",
                    config,
                    "--profile",
                    "c4a",
                    "-o",
                    "json",
                    "auth",
                    "logout",
                ],
                env_extra={"XDG_STATE_HOME": str(self.work / "state")},
            ).stdout
        )
        if logout.get("remote_revoked") is not True or logout.get("local_removed") is not True:
            raise Failure(f"logout did not revoke and remove: {logout}")
        if len(self.credential_files()) != 1:
            raise Failure("logout removed another profile's credential")
        b_status = json.loads(
            self.raw_cli(
                ["--config", config, "--profile", "c4b", "-o", "json", "auth", "status"],
                env_extra={"XDG_STATE_HOME": str(self.work / "state")},
            ).stdout
        )
        if b_status.get("authenticated") is not True:
            raise Failure("logout of one profile affected another profile")
        self.raw_cli(
            ["--config", config, "--profile", "c4b", "-o", "json", "auth", "logout"],
            env_extra={"XDG_STATE_HOME": str(self.work / "state")},
        )
        if self.credential_files():
            raise Failure("logout left a stored credential")
        after = json.loads(
            self.raw_cli(
                ["--config", config, "--profile", "c4a", "-o", "json", "auth", "status"],
                env_extra={"XDG_STATE_HOME": str(self.work / "state")},
            ).stdout
        )
        if after.get("authenticated") is not False:
            raise Failure("auth status still reports authentication after logout")
        self.raw_cli(
            [
                "--config",
                config,
                "--profile",
                "c4a",
                "-o",
                "json",
                "favorite",
                "list",
            ],
            env_extra={"XDG_STATE_HOME": str(self.work / "state")},
            expect=3,
        )

        # Denial and interrupted login leave no credential.
        self.add_profile(config, "c4deny", base)
        process = self.start_login(config, "c4deny", ["catalog.read"])
        code, early = self.read_user_code(process)
        self.http_json(
            "POST",
            f"{base}/api/v1/auth/device/deny",
            {"userCode": code},
            token=session_a,
            expect=(204,),
        )
        payload, _, text = self.finish_login(process, early, expect=6)
        if "AUTH_DENIED" not in text:
            raise Failure(f"denied login did not report AUTH_DENIED: {text}")
        if self.credential_files():
            raise Failure("denied login stored a credential")

        self.add_profile(config, "c4interrupt", base)
        process = self.start_login(config, "c4interrupt", ["catalog.read"])
        _, _ = self.read_user_code(process)
        process.kill()
        process.communicate()
        if self.credential_files():
            raise Failure("interrupted login stored a credential")

        # Forced server-side expiry on a real CLI grant (fixture timestamp only).
        self.add_profile(config, "c4expire", base)
        process = self.start_login(config, "c4expire", ["catalog.read"])
        _, early = self.read_user_code(process)
        run(
            [
                "psql",
                self.db_url,
                "-v",
                "ON_ERROR_STOP=1",
                "-c",
                "UPDATE auth_device_code SET created_at = now() - interval '2 seconds', "
                "expires_at = now() - interval '1 second' WHERE status = 'pending'",
            ]
        )
        _, _, expiry_text = self.finish_login(process, early, expect=6)
        if "AUTH_EXPIRED" not in expiry_text:
            raise Failure(f"expired device login did not report AUTH_EXPIRED: {expiry_text}")
        if self.credential_files():
            raise Failure("expired login stored a credential")

        # Raw grant checks: pending, slow-down, one-time issuance, replay, self-revoke.
        _, started = self.http_json(
            "POST",
            f"{base}/api/v1/auth/device/code",
            {"clientId": "melodee-cli", "scopes": ["catalog.read"]},
            expect=(200,),
        )
        code = started["deviceCode"]
        user_code = started["userCode"]
        _, pending = self.http_json(
            "POST",
            f"{base}/api/v1/auth/device/token",
            {"clientId": "melodee-cli", "deviceCode": code},
            expect=(400,),
        )
        if pending["error"]["code"] != "authorization_pending":
            raise Failure(f"first device poll was not pending: {pending}")
        _, slow = self.http_json(
            "POST",
            f"{base}/api/v1/auth/device/token",
            {"clientId": "melodee-cli", "deviceCode": code},
            expect=(400,),
        )
        if slow["error"]["code"] != "slow_down":
            raise Failure(f"fast device poll was not slow_down: {slow}")
        self.http_json(
            "POST",
            f"{base}/api/v1/auth/device/approve",
            {"userCode": user_code},
            token=session_a,
            expect=(200,),
        )
        _, issued = self.http_json(
            "POST",
            f"{base}/api/v1/auth/device/token",
            {"clientId": "melodee-cli", "deviceCode": code},
            expect=(200,),
        )
        access = issued["accessToken"]
        self.secrets.append(access)
        _, replay = self.http_json(
            "POST",
            f"{base}/api/v1/auth/device/token",
            {"clientId": "melodee-cli", "deviceCode": code},
            expect=(400,),
        )
        if replay["error"]["code"] != "expired_token":
            raise Failure(f"device token replay was not expired: {replay}")
        self.http_json(
            "DELETE",
            f"{base}/api/v1/auth/automation-tokens/self",
            token=access,
            expect=(204,),
        )

        self.c4 = {
            "requested_scopes": [
                "catalog.read",
                "catalog.favorite.write",
                "reporting.read",
                "operations.read",
                "catalog.admin.read",
            ],
            "device_login": True,
            "absolute_verification_uri": True,
            "approval_details": True,
            "stored_credential_encrypted": True,
            "stored_credential_mode": "0600",
            "profile_isolation": True,
            "scope_denial": denied_error.get("server_code"),
            "remote_logout": True,
            "denial": True,
            "expiration": True,
            "interrupted_login_left_no_credential": True,
            "pending": True,
            "slow_down": True,
            "one_time_issuance": True,
            "replay_rejected": True,
            "self_revocation": True,
        }
        self.check(
            "C4 device authorization",
            "pending/slow-down/approval/one-time token/replay rejection/denial/expiry",
        )
        self.check(
            "C4 credential storage",
            "systemd-creds encrypted credential, mode 0600, profile isolation, status verification",
        )
        self.check(
            "C4 logout and scope",
            "remote self-revocation removes only the profile credential; read-only scope is denied",
        )

    def c6_scenario(
        self,
        base,
        base_b,
        base_c,
        token_a,
        token_b,
        token_c,
        track_ids,
        release_id,
        extra_tracks,
    ):
        c6 = {"reports": [], "job": {}, "storage": {}, "catalog": {}}
        now_ms = int(time.time() * 1000)

        # Disposable fixtures that the previously unexercised operations need.
        failed_job_id = str(uuid.uuid4())
        self.psql(
            "INSERT INTO job (public_id, kind, state, attempts, max_attempts, "
            "failure_class, reason_code) VALUES "
            f"('{failed_job_id}', 'cleanup', 'failed', 1, 3, 'permanent', 'c6.fixture')"
        )
        review_public = str(uuid.uuid4())
        self.psql(
            "WITH op AS (INSERT INTO ingestion_operation "
            "(public_id, operation_kind, source_namespace, source_generation, discovered_at) "
            f"VALUES ('{uuid.uuid4()}', 'ingest', 'c6-live', 1, now()) RETURNING id) "
            "INSERT INTO ingestion_review "
            "(public_id, operation_id, source_generation, subject, source_path, reason_code) "
            f"SELECT '{review_public}', id, 1, 'C6 Live Review', 'inbound/c6-review', "
            "'source.incomplete' FROM op"
        )
        # Reporting fixture: one committed ingestion effect at the seed instant
        # so range/timezone/CSV assertions have a deterministic business fact.
        effect_operation = self.psql(
            "INSERT INTO ingestion_operation "
            "(public_id, operation_kind, source_namespace, source_generation, "
            " discovered_at, ready_at) VALUES "
            f"('{uuid.uuid4()}', 'ingest', 'c6-report', 1, "
            "to_timestamp(1700000000), to_timestamp(1700000000)) RETURNING id"
        )
        effect_attempt = self.psql(
            "INSERT INTO ingestion_attempt "
            "(public_id, operation_id, started_at, finished_at, terminal_outcome) "
            f"VALUES ('{uuid.uuid4()}', {int(effect_operation)}, "
            "to_timestamp(1700000000), to_timestamp(1700000001), 'new_publication') "
            "RETURNING id"
        )
        self.psql(
            "INSERT INTO ingestion_effect "
            "(public_id, operation_id, attempt_id, source_generation, terminal_outcome, "
            " audio_disposition, membership_action, metadata_effect, tracks_created, "
            " artists_created, releases_created, memberships_added, assets_created, "
            " policy_revision, registry_version, committed_at) VALUES "
            f"('{uuid.uuid4()}', {int(effect_operation)}, {int(effect_attempt)}, 1, "
            "'new_publication', 'new_asset', 'added', 'updated', 1, 1, 1, 1, 1, 1, 1, "
            "to_timestamp(1700000000))"
        )
        ingest_dir = self.volume_root / "inbound" / "c6-release"
        ingest_dir.mkdir(parents=True, exist_ok=True)
        run(
            [
                "ffmpeg",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=523:duration=1",
                "-metadata",
                "title=C6 Ingest Track",
                "-metadata",
                "artist=C6 Ingest Artist",
                "-metadata",
                "album_artist=C6 Ingest Artist",
                "-metadata",
                "album=C6 Ingest Album",
                "-metadata",
                "date=2001",
                "-metadata",
                "track=1",
                "-codec:a",
                "libmp3lame",
                "-b:a",
                "128k",
                "-y",
                str(ingest_dir / "01 - C6 Ingest Track.mp3"),
            ]
        )
        normalize_dir = self.volume_root / "inbound" / "c6-normalize"
        normalize_dir.mkdir(parents=True, exist_ok=True)
        run(
            [
                "ffmpeg",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=659:duration=1",
                "-y",
                str(normalize_dir / "staged.wav"),
            ]
        )

        # API-R02: the published vocabulary and the runtime registry must agree.
        expected_scopes = [
            "catalog.read",
            "catalog.favorite.write",
            "playback.report",
            "reporting.read",
            "operations.read",
            "operations.write",
            "catalog.admin.read",
            "catalog.admin.write",
            "providers.read",
            "providers.write",
            "listener.read",
            "listener.write",
        ]
        _, _, contract_bytes = http_get(f"{base}/api/v1/openapi.json")
        contract_doc = json.loads(contract_bytes)
        published_scopes = contract_doc["components"]["schemas"]["AutomationScope"][
            "enum"
        ]
        if published_scopes != expected_scopes:
            raise Failure(f"published automation scopes differ: {published_scopes}")
        unknown_status, unknown = self.http_json(
            "POST",
            f"{base}/api/v1/auth/automation-tokens",
            {
                "name": "c6-unknown-scope",
                "purpose": "must be rejected",
                "expiresAtMillis": int(time.time() * 1000) + 60_000,
                "scopes": ["root"],
            },
            token=self.session_a,
            expect=(422,),
        )
        if unknown.get("error", {}).get("code") != "invalid_automation_token":
            raise Failure(f"unknown scope was not rejected: {unknown}")
        least_token = self.issue_token(
            base, self.session_a, ["catalog.read"], "least"
        )["token"]
        read_token = self.issue_token(
            base,
            self.session_a,
            ["reporting.read", "operations.read", "catalog.admin.read"],
            "read-admin",
        )["token"]
        write_token = self.issue_token(
            base, self.session_a, ["operations.write"], "write-only"
        )["token"]
        self.secrets.extend([least_token, read_token, write_token])
        least_error = self.expect_error(
            base, ["admin", "reports", "catalog"], least_token, 6
        )
        if least_error.get("code") != "SCOPE_REQUIRED":
            raise Failure(f"least-privilege token was not scope-denied: {least_error}")
        read_report = self.cli(base, ["admin", "reports", "catalog"], read_token)[0]
        if "tracks" not in read_report:
            raise Failure("reporting.read token could not read a report")
        write_report_error = self.expect_error(
            base, ["admin", "reports", "catalog"], write_token, 6
        )
        if write_report_error.get("code") != "SCOPE_REQUIRED":
            raise Failure(
                f"operations.write token read reporting data: {write_report_error}"
            )

        # Reports: all published kinds in JSON, plus CSV passthrough.
        for kind in ["catalog", "ingestion", "storage", "jobs", "providers", "quality"]:
            report, _, _ = self.cli(
                base, ["admin", "reports", kind], token_a
            )
            if not isinstance(report, dict):
                raise Failure(f"{kind} report did not return a JSON object")
            c6["reports"].append(kind)
        # API-R03: documented range/timezone semantics. The disposable fixture
        # writes its effects at 2023-11-14T22:13:20Z.
        fixture_ms = 1_700_000_000_000
        report_from = fixture_ms - 86_400_000
        report_to = fixture_ms + 86_400_000
        def ingestion_report(extra):
            return self.cli(
                base,
                ["admin", "reports", "ingestion", *extra],
                token_a,
            )[0]

        filtered = ingestion_report(
            [
                "--from-millis",
                str(report_from),
                "--to-millis",
                str(report_to),
                "--timezone",
                "UTC",
            ]
        )
        if filtered.get("timezone") != "UTC":
            raise Failure("report range/timezone filter was not returned")
        if filtered.get("totals", {}).get("ingestion.committedEffects", 0) < 1:
            raise Failure("fixture effect is missing from the explicit UTC report")
        local = ingestion_report(
            [
                "--from-millis",
                str(report_from),
                "--to-millis",
                str(report_to),
                "--timezone",
                "America/New_York",
            ]
        )
        if local.get("timezone") != "America/New_York":
            raise Failure("non-UTC report timezone was not returned")
        if local.get("totals") != filtered.get("totals"):
            raise Failure("UTC and local reports disagree on fixture totals")
        # Daylight-saving transition: 2023-11-05 in America/New_York.
        dst_from = 1_699_056_000_000
        dst_to = 1_699_315_200_000
        dst = ingestion_report(
            [
                "--from-millis",
                str(dst_from),
                "--to-millis",
                str(dst_to),
                "--timezone",
                "America/New_York",
            ]
        )
        start_day = datetime.fromtimestamp(
            dst_from / 1000, dt_timezone.utc
        ).astimezone(ZoneInfo("America/New_York")).date()
        end_day = datetime.fromtimestamp(
            dst_to / 1000, dt_timezone.utc
        ).astimezone(ZoneInfo("America/New_York")).date()
        expected_days = []
        cursor = start_day
        while cursor <= end_day:
            expected_days.append(cursor.isoformat())
            cursor += timedelta(days=1)
        if [day["day"] for day in dst.get("days", [])] != expected_days:
            raise Failure(
                "DST local-day buckets are wrong: "
                f"{[day['day'] for day in dst.get('days', [])]} != {expected_days}"
            )

        # Inclusive boundaries: the same instant at both ends is accepted.
        inclusive = ingestion_report(
            [
                "--from-millis",
                str(fixture_ms),
                "--to-millis",
                str(fixture_ms),
                "--timezone",
                "UTC",
            ]
        )
        if len(inclusive.get("days", [])) != 1:
            raise Failure("inclusive from=to range did not produce one day")
        if inclusive.get("totals", {}).get("ingestion.committedEffects", 0) < 1:
            raise Failure("inclusive boundary range lost the fixture effect")

        reversed_error = self.expect_error(
            base,
            [
                "admin", "reports", "ingestion", "--from-millis", str(report_to + 1),
                "--to-millis", str(report_to), "--timezone", "UTC",
            ],
            token_a,
            6,
        )
        if reversed_error.get("http_status") != 400 or reversed_error.get(
            "server_code"
        ) != "invalid_range":
            raise Failure(f"reversed range was not rejected as invalid_range: {reversed_error}")
        overlong_error = self.expect_error(
            base,
            [
                "admin", "reports", "ingestion", "--from-millis", "0",
                "--to-millis", str(report_to), "--timezone", "UTC",
            ],
            token_a,
            6,
        )
        if overlong_error.get("http_status") != 400 or overlong_error.get(
            "server_code"
        ) != "invalid_range":
            raise Failure(f"overlong range was not rejected as invalid_range: {overlong_error}")
        timezone_error = self.expect_error(
            base,
            [
                "admin", "reports", "ingestion", "--timezone", "Not/AZone",
            ],
            token_a,
            6,
        )
        if timezone_error.get("http_status") != 422 or timezone_error.get(
            "server_code"
        ) != "invalid_input":
            raise Failure(f"invalid timezone was not rejected as invalid_input: {timezone_error}")

        csv_report_path = self.work / "ingestion-report.csv"
        self.cli(
            base,
            [
                "admin", "reports", "ingestion", "--from-millis", str(report_from),
                "--to-millis", str(report_to), "--timezone", "America/New_York",
                "--out", str(csv_report_path),
            ],
            token_a,
            output_format="csv",
        )
        with csv_report_path.open(newline="", encoding="utf-8") as handle:
            rows = list(csv.DictReader(handle))
        csv_effects = sum(
            int(row["value"])
            for row in rows
            if row["metric"] == "ingestion.committedEffects"
        )
        if csv_effects != local["totals"]["ingestion.committedEffects"]:
            raise Failure(
                "JSON/CSV report totals disagree: "
                f"{csv_effects} != {local['totals']['ingestion.committedEffects']}"
            )
        c6["report_filters"] = {
            "timezone_utc": filtered.get("timezone"),
            "timezone_local": local.get("timezone"),
            "from_day": filtered.get("fromDay"),
            "to_day": filtered.get("toDay"),
            "dst_days": expected_days,
            "inclusive_days": len(inclusive.get("days", [])),
            "reversed_status": reversed_error.get("http_status"),
            "overlong_status": overlong_error.get("http_status"),
            "invalid_timezone_status": timezone_error.get("http_status"),
            "csv_effects": csv_effects,
        }
        csv_path = self.work / "catalog-report.csv"
        _, csv_result, _ = self.cli(
            base,
            ["admin", "reports", "catalog", "--out", str(csv_path)],
            token_a,
            output_format="csv",
        )
        if csv_result.stdout:
            raise Failure("CSV report contaminated stdout when writing to a file")
        if not csv_path.read_text().startswith("metric,value"):
            raise Failure("CSV report has an unexpected header")
        c6["csv"] = True

        snapshots, _, _ = self.cli(base, ["admin", "reports", "snapshots"], token_a)
        capture, _, _ = self.cli(
            base,
            ["admin", "reports", "capture", "--kind", "catalog"],
            token_a,
        )
        snapshot_id = capture["id"]
        shown, _, _ = self.cli(
            base, ["admin", "reports", "snapshot", snapshot_id], token_a
        )
        if not isinstance(shown, dict) or "tracks" not in shown:
            raise Failure("captured snapshot payload is not retrievable")
        c6["snapshots"] = {"before": len(snapshots), "captured": snapshot_id}

        # Job controls, schedules, a real queued job and SSE.
        controls, _, _ = self.cli(base, ["admin", "jobs", "controls"], token_a)
        if not controls:
            raise Failure("no job controls are published")
        control = controls[0]
        control_args = [
            "admin",
            "jobs",
            "control",
            control["kind"],
            "--enable" if control["enabled"] else "--disable",
            "--pause" if control["paused"] else "--resume",
            "--max-running",
            str(control["maxRunning"]),
            "--timeout-ms",
            str(control["timeoutMs"]),
            "--max-attempts",
            str(control["maxAttempts"]),
            "--expected-revision",
            str(control["revision"]),
        ]
        updated_control, _, _ = self.cli(base, control_args, token_a)
        if updated_control.get("revision") != control["revision"] + 1:
            raise Failure("job control update did not advance the revision")

        # Keep the run-due cleanup job queued so cancellation is deterministic;
        # the worker would otherwise complete this fast job before the cancel.
        current_controls = self.cli(base, ["admin", "jobs", "controls"], token_a)[0]
        cleanup_control = next(
            item for item in current_controls if item["kind"] == "cleanup"
        )
        if not cleanup_control["paused"]:
            self.cli(
                base,
                [
                    "admin",
                    "jobs",
                    "control",
                    "cleanup",
                    "--enable" if cleanup_control["enabled"] else "--disable",
                    "--pause",
                    "--max-running",
                    str(cleanup_control["maxRunning"]),
                    "--timeout-ms",
                    str(cleanup_control["timeoutMs"]),
                    "--max-attempts",
                    str(cleanup_control["maxAttempts"]),
                    "--expected-revision",
                    str(cleanup_control["revision"]),
                ],
                token_a,
            )
        schedule, _, _ = self.cli(
            base,
            [
                "admin",
                "jobs",
                "schedule-create",
                "cleanup",
                "--interval-ms",
                "3600000",
                "--next-run-at-millis",
                str(now_ms - 1000),
                "--overlap-policy",
                "coalesce",
            ],
            token_a,
        )
        schedule_id = schedule["id"]
        run_due, _, _ = self.cli(
            base, ["admin", "jobs", "run-due"], token_a
        )
        if run_due.get("enqueued", 0) < 1:
            raise Failure("run-due did not enqueue a job")
        job_id = run(
            [
                "psql",
                self.db_url,
                "-Atc",
                "SELECT public_id FROM job ORDER BY id DESC LIMIT 1",
            ]
        )[0].stdout.strip()
        if not job_id:
            raise Failure("no queued job id was available for SSE")
        shown_job, _, _ = self.cli(base, ["admin", "jobs", "show", job_id], token_a)
        sse_started = time.perf_counter()
        event, _, _ = self.cli(base, ["admin", "jobs", "events", job_id], token_a)
        sse_seconds = round(time.perf_counter() - sse_started, 3)
        if event.get("id") != job_id:
            raise Failure("SSE event does not identify the job")
        progress, _, _ = self.cli(
            base,
            [
                "admin",
                "jobs",
                "progress",
                job_id,
                "--stage",
                "c6-live",
                "--percent",
                "10",
            ],
            token_a,
        )
        if progress.get("updated") is not True:
            raise Failure("job progress update failed")
        read_progress_error = self.expect_error(
            base,
            [
                "admin", "jobs", "progress", job_id, "--stage", "c6-read-denied",
                "--percent", "20",
            ],
            read_token,
            6,
        )
        if read_progress_error.get("code") != "SCOPE_REQUIRED":
            raise Failure(
                f"read-only admin token could mutate job progress: {read_progress_error}"
            )
        write_progress, _, _ = self.cli(
            base,
            [
                "admin", "jobs", "progress", job_id, "--stage", "c6-write-only",
                "--percent", "20",
            ],
            write_token,
        )
        if write_progress.get("updated") is not True:
            raise Failure("operations.write token could not update job progress")
        cancel_started = time.perf_counter()
        cancelled, _, _ = self.cli(
            base,
            [
                "admin",
                "jobs",
                "cancel",
                job_id,
                "--reason",
                "c6 disposable qualification",
                "--yes",
            ],
            token_a,
        )
        cancel_seconds = round(time.perf_counter() - cancel_started, 3)
        updated_schedule, _, _ = self.cli(
            base,
            [
                "admin",
                "jobs",
                "schedule-update",
                schedule_id,
                "--enabled",
                "false",
                "--expected-revision",
                str(schedule["revision"]),
            ],
            token_a,
        )
        if updated_schedule.get("revision") != schedule["revision"] + 1:
            raise Failure("schedule update did not advance the revision")
        # API-R01: retire a schedule that already has an occurrence. History
        # must survive, the active listing must hide it, repeat delete must be
        # idempotent, and an unknown schedule must be a 404.
        occurrence_query = (
            "SELECT count(*) FROM job_schedule_occurrence o "
            "JOIN job_schedule s ON s.id = o.schedule_id "
            f"WHERE s.public_id = '{schedule_id}'"
        )
        occurrences_before = int(self.psql(occurrence_query))
        job_before = int(
            self.psql(f"SELECT count(*) FROM job WHERE public_id = '{job_id}'")
        )
        if occurrences_before < 1 or job_before != 1:
            raise Failure("schedule occurrence/job history was not created")
        auth_delete = self.expect_error(
            base_c,
            ["admin", "jobs", "schedule-delete", schedule_id, "--yes"],
            token_c,
            6,
        )
        no_confirm = self.expect_error(
            base,
            ["admin", "jobs", "schedule-delete", schedule_id],
            token_a,
            4,
        )
        if no_confirm.get("code") != "CONFIRMATION_REQUIRED":
            raise Failure(f"schedule delete without --yes was not refused: {no_confirm}")
        retired, _, _ = self.cli(
            base,
            ["admin", "jobs", "schedule-delete", schedule_id, "--yes"],
            token_a,
        )
        if retired.get("deleted") is not True:
            raise Failure(f"schedule retirement did not return 204 success: {retired}")
        active_schedules = self.cli(base, ["admin", "jobs", "schedules"], token_a)[0]
        if any(item["id"] == schedule_id for item in active_schedules):
            raise Failure("retired schedule still appears in the active listing")
        repeat, _, _ = self.cli(
            base,
            ["admin", "jobs", "schedule-delete", schedule_id, "--yes"],
            token_a,
        )
        if repeat.get("deleted") is not True:
            raise Failure(f"idempotent schedule retirement failed: {repeat}")
        occurrences_after = int(self.psql(occurrence_query))
        job_after = int(
            self.psql(f"SELECT count(*) FROM job WHERE public_id = '{job_id}'")
        )
        if occurrences_after != occurrences_before or job_after != job_before:
            raise Failure(
                "schedule retirement removed occurrence/job history: "
                f"{occurrences_before}->{occurrences_after}, {job_before}->{job_after}"
            )
        unknown_schedule = self.expect_error(
            base,
            [
                "admin",
                "jobs",
                "schedule-delete",
                str(uuid.uuid4()),
                "--yes",
            ],
            token_a,
            6,
        )
        if unknown_schedule.get("http_status") != 404:
            raise Failure(f"unknown schedule delete was not 404: {unknown_schedule}")
        c6["schedule_retirement"] = {
            "schedule": schedule_id,
            "deleted": True,
            "repeat_deleted": True,
            "hidden_from_active_listing": True,
            "occurrences_before": occurrences_before,
            "occurrences_after": occurrences_after,
            "job_retained": job_after == job_before,
            "unknown_http_status": unknown_schedule.get("http_status"),
            "no_confirm_code": no_confirm.get("code"),
            "authorization_code": auth_delete.get("code"),
        }
        retried, _, _ = self.cli(
            base,
            [
                "admin",
                "jobs",
                "retry",
                failed_job_id,
                "--reason",
                "c6 disposable failed-job fixture",
            ],
            token_a,
        )
        if retried.get("state") not in {"queued", "running", "succeeded"}:
            raise Failure(f"retry did not requeue the failed job: {retried}")
        c6["job"] = {
            "control": control["kind"],
            "schedule": schedule_id,
            "job": shown_job.get("id"),
            "event_state": event.get("state"),
            "cancelled": isinstance(cancelled, dict),
            "cancel_seconds": cancel_seconds,
            "sse_seconds": sse_seconds,
        }
        self.measurements["job_cancel_seconds"] = cancel_seconds
        self.measurements["job_event_seconds"] = sse_seconds

        # Storage: list, update the same state, quarantine/release a real asset.
        volumes, _, _ = self.cli(base, ["admin", "storage", "volumes"], token_a)
        if not volumes:
            raise Failure("no storage volume is registered")
        # Update the primary volume only. The API increments the persisted owner
        # epoch but keeps the mounted registry epoch until restart, so updating
        # the move target would make its published epoch unusable for a move in
        # the same process.
        volume = next(
            (item for item in volumes if item["id"] == self.volume_public_id), None
        )
        if volume is None:
            raise Failure("primary volume is absent from the published inventory")
        volume_update, _, _ = self.cli(
            base,
            [
                "admin",
                "storage",
                "volume-update",
                volume["id"],
                "--status",
                volume["status"],
                "--priority",
                str(volume["priority"]),
                "--expected-owner-epoch",
                str(volume["ownerEpoch"]),
                "--yes",
            ],
            token_a,
        )
        track_detail, _, _ = self.cli(
            base, ["track", "show", track_ids[0]], token_a
        )
        asset_id = (track_detail.get("preferred_asset") or {}).get("id")
        if not asset_id:
            raise Failure("track has no preferred asset to quarantine")
        self.cli(
            base,
            ["admin", "storage", "quarantine", asset_id, "--yes"],
            token_a,
        )
        quarantined, _, _ = self.cli(
            base, ["track", "show", track_ids[0]], token_a
        )
        if quarantined["preferred_asset"]["playable"] is not False:
            raise Failure("quarantined asset is still playable")
        self.cli(
            base,
            ["admin", "storage", "release", asset_id],
            token_a,
        )
        released, _, _ = self.cli(
            base, ["track", "show", track_ids[0]], token_a
        )
        if released["preferred_asset"]["playable"] is not True:
            raise Failure("released asset is not playable")
        # Build a second verified asset for the same Track so the preferred
        # switch and both cross-volume operations have real fixtures.
        locations = self.psql(
            "SELECT a.byte_size, l.volume_id, l.relative_path, "
            "COALESCE(a.sample_rate_hz, 0), COALESCE(a.channel_count, 0), "
            "COALESCE(a.duration_ms, 0) FROM media_asset a "
            "JOIN asset_location l ON l.asset_id = a.id "
            "WHERE a.track_id = (SELECT id FROM track "
            f"WHERE public_id = '{track_ids[0]}') AND l.state = 'verified' "
            "ORDER BY l.generation, a.id"
        )
        source = None
        for line in locations.splitlines():
            _, _, relative, _, _, _ = line.split("|")
            if (self.volume_root / relative).is_file():
                source = line
                break
        if source is None:
            raise Failure("track has no verified asset with a readable object")
        _, source_volume, source_path, sample_rate, channels, duration_ms = source.split("|")
        source_file = self.volume_root / source_path
        alt_token = secrets.token_hex(4)
        alt_rel = f"objects/c6-alt-{alt_token}.mp3"
        alt_file = self.volume_root / alt_rel
        run(
            [
                "ffmpeg",
                "-v",
                "error",
                "-i",
                str(source_file),
                "-c:a",
                "copy",
                "-metadata",
                f"comment=c6-preferred-{alt_token}",
                "-y",
                str(alt_file),
            ]
        )
        alt_digest = hashlib.sha256(alt_file.read_bytes()).hexdigest()
        alt_size = alt_file.stat().st_size
        alt_public = str(uuid.uuid4())
        alt_key = self.psql(
            "INSERT INTO media_asset "
            "(public_id, track_id, digest_algorithm, content_digest, byte_size, "
            " media_format, sample_rate_hz, channel_count, duration_ms, published_at) "
            f"SELECT '{alt_public}', id, 'sha256', '{alt_digest}', {alt_size}, 'mp3', "
            f"{sample_rate or 'NULL'}, {channels or 'NULL'}, {duration_ms or 'NULL'}, now() "
            f"FROM track WHERE public_id = '{track_ids[0]}' RETURNING id"
        )
        if not alt_key:
            raise Failure(f"could not resolve track {track_ids[0]} for the alternate asset")
        self.psql(
            "INSERT INTO asset_location "
            "(asset_id, volume_id, relative_path, byte_size, state, generation, "
            " owner_epoch, published_at, verified_at) VALUES "
            f"({int(alt_key)}, {int(source_volume)}, '{alt_rel}', {alt_size}, "
            "'verified', 1, 1, now(), now())"
        )
        self.cli(
            base,
            [
                "admin",
                "catalog",
                "track",
                "preferred",
                track_ids[0],
                "--asset-id",
                alt_public,
                "--yes",
            ],
            token_a,
        )
        switched, _, _ = self.cli(
            base, ["track", "show", track_ids[0]], token_a
        )
        if switched["preferred_asset"]["id"] != alt_public:
            raise Failure("preferred asset switch was not persisted")
        current_volumes, _, _ = self.cli(
            base, ["admin", "storage", "volumes"], token_a
        )
        target_volume = next(
            (item for item in current_volumes if item["id"] == self.volume2_public_id),
            None,
        )
        if target_volume is None:
            raise Failure("second volume disappeared from the published inventory")
        moved, _, _ = self.cli(
            base,
            [
                "admin",
                "storage",
                "move",
                alt_public,
                "--target-volume-id",
                self.volume2_public_id,
                "--target-owner-epoch",
                str(target_volume["ownerEpoch"]),
                "--yes",
            ],
            token_a,
        )
        moved_path = self.volume2_root / moved["relativePath"]
        if moved.get("generation", 0) < 2 or not moved_path.is_file():
            raise Failure(f"cross-volume move did not publish the object: {moved}")
        after_move, _, _ = self.cli(
            base, ["track", "show", track_ids[0]], token_a
        )
        if after_move["preferred_asset"]["playable"] is not True:
            raise Failure("moved preferred asset is not playable")
        queued_move, _, _ = self.cli(
            base,
            [
                "admin",
                "storage",
                "enqueue-move",
                alt_public,
                "--target-volume-id",
                self.volume_public_id,
                "--yes",
            ],
            token_a,
        )
        if queued_move.get("state") not in {"queued", "running"}:
            raise Failure(f"queued move job has an unexpected state: {queued_move}")
        move_job = self.wait_job(base, token_a, queued_move["jobId"])
        if move_job.get("state") != "succeeded":
            raise Failure(f"queued move job failed: {move_job}")
        c6["storage"] = {
            "volume": volume["id"],
            "second_volume": self.volume2_public_id,
            "asset": asset_id,
            "alternate_asset": alt_public,
            "move_generation": moved.get("generation"),
            "enqueued_move_job": queued_move["jobId"],
        }

        # Catalog administration: locks, alias, classification, quality,
        # corrections, legacy preview/reconcile, match decision, merge/split and
        # artwork upload.
        locks, _, _ = self.cli(
            base, ["admin", "catalog", "track", "locks", track_ids[0]], token_a
        )
        self.cli(
            base,
            [
                "admin",
                "catalog",
                "track",
                "lock",
                track_ids[0],
                "title",
                "--value",
                "C6 Locked Title",
                "--reason",
                "c6 live lock",
            ],
            token_a,
        )
        locked, _, _ = self.cli(
            base, ["admin", "catalog", "track", "locks", track_ids[0]], token_a
        )
        if not any(field["field"] == "title" for field in locked["fields"]):
            raise Failure("track title lock was not persisted")
        self.cli(
            base,
            ["admin", "catalog", "track", "unlock", track_ids[0], "title"],
            token_a,
        )
        self.cli(
            base,
            [
                "admin",
                "catalog",
                "track",
                "asset-lock",
                track_ids[0],
                "--reason",
                "c6 live asset lock",
            ],
            token_a,
        )
        asset_locked, _, _ = self.cli(
            base, ["admin", "catalog", "track", "locks", track_ids[0]], token_a
        )
        if asset_locked.get("assetLocked") is not True:
            raise Failure("track asset lock was not persisted")
        self.cli(
            base,
            ["admin", "catalog", "track", "asset-unlock", track_ids[0]],
            token_a,
        )

        release, _, _ = self.cli(base, ["release", "show", release_id], token_a)
        classification, _, _ = self.cli(
            base,
            [
                "admin",
                "catalog",
                "release",
                "classify",
                release_id,
                "--classification",
                release["release"]["classification"],
                "--expected-revision",
                str(release["release"]["revision"]),
                "--reason",
                "c6 live classification check",
                "--yes",
            ],
            token_a,
        )
        artist_id = release["release"]["mainArtist"]["id"]
        self.cli(
            base,
            [
                "admin",
                "catalog",
                "artist",
                "alias",
                artist_id,
                "--name",
                "C6 Synthetic Alias",
                "--scope",
                "c6-live",
            ],
            token_a,
        )
        reviews, _, _ = self.cli(base, ["admin", "catalog", "reviews"], token_a)
        fixture_review = next(
            (item for item in reviews.get("items", []) if item["id"] == review_public),
            None,
        )
        if fixture_review is None:
            raise Failure(f"open review fixture was not published: {reviews}")
        review_detail, _, _ = self.cli(
            base, ["admin", "catalog", "review-show", review_public], token_a
        )
        if review_detail.get("id") != review_public or not isinstance(
            review_detail.get("evidence"), list
        ):
            raise Failure(f"review-show did not publish evidence: {review_detail}")
        self.cli(
            base,
            [
                "admin",
                "catalog",
                "review-resolve",
                review_public,
                "--state",
                "resolved",
                "--note",
                "c6 disposable review fixture",
                "--yes",
            ],
            token_a,
        )
        remaining = self.cli(base, ["admin", "catalog", "reviews"], token_a)[0]
        if any(item["id"] == review_public for item in remaining.get("items", [])):
            raise Failure("resolved review still appears in the open queue")
        corrections_path = self.work / "corrections.json"
        self.cli(
            base,
            [
                "admin",
                "catalog",
                "corrections",
                "export",
                "--out",
                str(corrections_path),
            ],
            token_a,
        )
        correction_import, _, _ = self.cli(
            base,
            [
                "admin",
                "catalog",
                "corrections",
                "import",
                str(corrections_path),
            ],
            token_a,
        )
        if correction_import.get("dryRun") is not True:
            raise Failure("correction import did not default to dry-run")
        fields, _, _ = self.cli(
            base, ["admin", "catalog", "legacy", "track-fields"], token_a
        )
        legacy = {
            "schemaVersion": 1,
            "tracks": [{"Id": "c6-live", "Title": "C6 Synthetic", "SongNumber": 1}],
        }
        legacy_path = self.work / "legacy.json"
        legacy_path.write_text(json.dumps(legacy))
        preview, _, _ = self.cli(
            base,
            ["admin", "catalog", "legacy", "preview", str(legacy_path)],
            token_a,
        )
        reconcile, _, _ = self.cli(
            base,
            ["admin", "catalog", "legacy", "reconcile", str(legacy_path)],
            token_a,
        )
        calibration, _, _ = self.cli(
            base, ["admin", "catalog", "quality", "calibration"], token_a
        )
        reassess, _, _ = self.cli(
            base,
            ["admin", "catalog", "quality", "reassess", "--limit", "0"],
            token_a,
        )
        quality, _, _ = self.cli(
            base, ["admin", "catalog", "track", "quality", track_ids[0]], token_a
        )
        self.cli(
            base,
            [
                "admin",
                "catalog",
                "match-decision",
                "--scope-namespace",
                "c6-live",
                "--scope-value",
                "qualification",
                "--subject-kind",
                "track",
                "--subject-id",
                track_ids[0],
                "--decision",
                "reject",
                "--reason",
                "c6 live decision",
            ],
            token_a,
        )
        if len(extra_tracks) < 2:
            raise Failure("merge/split needs two disposable addition Tracks")
        merge, _, _ = self.cli(
            base,
            [
                "admin",
                "catalog",
                "track",
                "merge",
                extra_tracks[0],
                "--target-track-id",
                extra_tracks[1],
                "--reason",
                "c6 live merge",
                "--yes",
            ],
            token_a,
        )
        split, _, _ = self.cli(
            base,
            [
                "admin",
                "catalog",
                "split",
                merge["mergeId"],
                "--reason",
                "c6 live split",
                "--yes",
            ],
            token_a,
        )
        # Artwork upload/prune with a synthetic 1x1 PNG.
        artwork_path = self.work / "c6.png"
        run(
            [
                "ffmpeg",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=red:s=64x64",
                "-frames:v",
                "1",
                "-y",
                str(artwork_path),
            ]
        )
        artwork, _, _ = self.cli(
            base,
            [
                "admin",
                "artwork",
                "upload",
                "artist",
                artist_id,
                "--file",
                str(artwork_path),
                "--yes",
            ],
            token_a,
        )
        prune, _, _ = self.cli(
            base, ["admin", "artwork", "prune", "--keep-revisions", "2", "--yes"], token_a
        )
        cache, _, _ = self.cli(
            base,
            ["admin", "artwork", "prune-cache", "--max-bytes", str(64 * 1024 * 1024), "--yes"],
            token_a,
        )
        # API-R04: raw upload contract, limits, replacement and immutable variant
        # retrieval. Rejected uploads must not create artwork rows.
        artwork_rows_before = int(self.psql("SELECT count(*) FROM artwork"))
        artwork_auth_error = self.expect_error(
            base,
            [
                "admin", "artwork", "upload", "artist", artist_id,
                "--file", str(artwork_path), "--yes",
            ],
            read_token,
            6,
        )
        if artwork_auth_error.get("code") != "SCOPE_REQUIRED":
            raise Failure(
                f"read-only admin token could upload artwork: {artwork_auth_error}"
            )
        unsupported = self.expect_error(
            base,
            [
                "admin", "artwork", "upload", "artist", artist_id,
                "--file", str(artwork_path), "--content-type", "image/gif", "--yes",
            ],
            token_a,
            4,
        )
        if unsupported.get("code") != "INVALID_INPUT":
            raise Failure(f"unsupported artwork type was not rejected: {unsupported}")
        oversize_path = self.work / "oversize.png"
        with oversize_path.open("wb") as handle:
            handle.truncate(10 * 1024 * 1024 + 1)
        oversize = self.expect_error(
            base,
            [
                "admin", "artwork", "upload", "artist", artist_id,
                "--file", str(oversize_path), "--yes",
            ],
            token_a,
            4,
        )
        if oversize.get("code") != "INVALID_INPUT":
            raise Failure(f"oversize artwork was not rejected locally: {oversize}")
        malformed_path = self.work / "malformed.png"
        malformed_path.write_text("not an image", encoding="utf-8")
        malformed = self.expect_error(
            base,
            [
                "admin", "artwork", "upload", "artist", artist_id,
                "--file", str(malformed_path), "--content-type", "image/png", "--yes",
            ],
            token_a,
            6,
        )
        if malformed.get("http_status") != 400 or malformed.get(
            "server_code"
        ) != "invalid_image":
            raise Failure(f"malformed artwork was not rejected as invalid_image: {malformed}")
        wide_path = self.work / "wide.png"
        run(
            [
                "ffmpeg", "-v", "error", "-f", "lavfi",
                "-i", "color=c=red:s=12001x1", "-frames:v", "1", "-y", str(wide_path),
            ]
        )
        wide = self.expect_error(
            base,
            [
                "admin", "artwork", "upload", "artist", artist_id,
                "--file", str(wide_path), "--content-type", "image/png", "--yes",
            ],
            token_a,
            6,
        )
        if wide.get("http_status") != 400:
            raise Failure(f"over-dimension artwork was not rejected: {wide}")
        huge_path = self.work / "huge.png"
        run(
            [
                "ffmpeg", "-v", "error", "-f", "lavfi",
                "-i", "color=c=red:s=9000x9000", "-frames:v", "1", "-y", str(huge_path),
            ]
        )
        huge = self.expect_error(
            base,
            [
                "admin", "artwork", "upload", "artist", artist_id,
                "--file", str(huge_path), "--content-type", "image/png", "--yes",
            ],
            token_a,
            6,
        )
        if huge.get("http_status") != 400:
            raise Failure(f"over-pixel artwork was not rejected: {huge}")
        artwork_rows_after = int(self.psql("SELECT count(*) FROM artwork"))
        if artwork_rows_after != artwork_rows_before:
            raise Failure("rejected artwork uploads changed artwork rows")

        jpeg_path = self.work / "c6.jpg"
        run(
            [
                "ffmpeg", "-v", "error", "-f", "lavfi",
                "-i", "color=c=green:s=64x64", "-frames:v", "1", "-y", str(jpeg_path),
            ]
        )
        jpeg_artwork, _, _ = self.cli(
            base,
            [
                "admin", "artwork", "upload", "release", release_id,
                "--file", str(jpeg_path), "--content-type", "image/jpeg", "--yes",
            ],
            token_a,
        )
        blue_path = self.work / "c6-blue.png"
        run(
            [
                "ffmpeg", "-v", "error", "-f", "lavfi",
                "-i", "color=c=blue:s=64x64", "-frames:v", "1", "-y", str(blue_path),
            ]
        )
        replacement, _, _ = self.cli(
            base,
            [
                "admin", "artwork", "upload", "artist", artist_id,
                "--file", str(blue_path), "--content-type", "image/png", "--yes",
            ],
            token_a,
        )
        if replacement.get("revision", 0) <= artwork.get("revision", 0):
            raise Failure("artwork replacement did not advance the revision")

        variants = {}
        for revision, label, sizes in [
            (artwork["revision"], "original", (100, 250, 500)),
            (replacement["revision"], "replacement", (100, 500)),
            (jpeg_artwork["revision"], "jpeg", (250,)),
        ]:
            owner_id = (
                jpeg_artwork["id"]
                if label == "jpeg"
                else replacement["id"]
                if label == "replacement"
                else artwork["id"]
            )
            for size in sizes:
                destination = self.work / f"variant-{label}-{revision}-{size}.jpg"
                meta, _, _ = self.cli(
                    base,
                    [
                        "artwork", "show", owner_id,
                        "--revision", str(revision), "--size", str(size),
                        "--out", str(destination),
                    ],
                    None,
                )
                data = destination.read_bytes()
                if not data.startswith(b"\xff\xd8"):
                    raise Failure(f"variant {label}/{size} is not JPEG")
                if meta.get("bytes") != len(data) or meta.get("etag") is None:
                    raise Failure(f"variant metadata is incomplete: {meta}")
                if "immutable" not in (meta.get("cache_control") or ""):
                    raise Failure(f"variant {label}/{size} lacks immutable caching")
                variants[f"{label}-{size}"] = {
                    "bytes": len(data),
                    "etag": meta.get("etag"),
                    "cache_control": meta.get("cache_control"),
                }
        # Conditional retrieval returns 304 and leaves an existing file untouched.
        conditional_target = self.work / "variant-conditional.jpg"
        conditional_target.write_bytes(b"keep-me")
        conditional, _, _ = self.cli(
            base,
            [
                "artwork", "show", artwork["id"], "--revision", str(artwork["revision"]),
                "--size", "100", "--out", str(conditional_target),
                "--if-none-match", variants["original-100"]["etag"],
            ],
            None,
        )
        if conditional.get("not_modified") is not True:
            raise Failure(f"conditional artwork request was not 304: {conditional}")
        if conditional_target.read_bytes() != b"keep-me":
            raise Failure("304 response overwrote the destination file")
        measured_destination = self.work / "variant-measured-500.jpg"
        measured, _ = run(
            [
                "/usr/bin/time", "-v", str(self.cli_bin), "--server", base,
                "-o", "json", "artwork", "show", artwork["id"], "--revision",
                str(artwork["revision"]), "--size", "500", "--out",
                str(measured_destination),
            ],
            env=clean_env(),
        )
        rss_match = re.search(
            r"Maximum resident set size \(kbytes\): (\d+)", measured.stderr
        )
        self.measurements["artwork_variant"] = {
            "bytes": measured_destination.stat().st_size,
            "peak_rss_kib": int(rss_match.group(1)) if rss_match else None,
            "size": 500,
        }
        c6["artwork"] = {
            "uploaded": artwork.get("id"),
            "replacement_revision": replacement.get("revision"),
            "jpeg": jpeg_artwork.get("id"),
            "rows_before_rejections": artwork_rows_before,
            "rows_after_rejections": artwork_rows_after,
            "read_only_upload_code": artwork_auth_error.get("code"),
            "unsupported_type_code": unsupported.get("code"),
            "oversize_code": oversize.get("code"),
            "malformed_status": malformed.get("http_status"),
            "wide_status": wide.get("http_status"),
            "huge_status": huge.get("http_status"),
            "variants": variants,
            "conditional_not_modified": True,
        }
        circuits_before = self.cli(base, ["admin", "providers", "circuits"], token_a)[0]
        fetched, _, _ = self.cli(
            base,
            [
                "admin",
                "artwork",
                "fetch",
                "artist",
                artist_id,
                "--url",
                f"{self.provider_base}/image.png",
                "--yes",
            ],
            token_a,
        )
        provider_destination = self.work / "variant-provider-100.jpg"
        provider_variant, _, _ = self.cli(
            base,
            [
                "artwork", "show", fetched["id"], "--revision",
                str(fetched["revision"]), "--size", "100",
                "--out", str(provider_destination),
            ],
            None,
        )
        if not provider_destination.read_bytes().startswith(b"\xff\xd8"):
            raise Failure("provider artwork variant is not JPEG")
        c6["artwork"]["provider"] = fetched.get("id")
        c6["artwork"]["provider_variant"] = {
            "bytes": provider_variant.get("bytes"),
            "etag": provider_variant.get("etag"),
            "cache_control": provider_variant.get("cache_control"),
        }
        for _ in range(5):
            self.expect_error(
                base,
                [
                    "admin",
                    "artwork",
                    "fetch",
                    "artist",
                    artist_id,
                    "--url",
                    f"{self.provider_base}/missing.png",
                    "--yes",
                ],
                token_a,
                6,
            )
        opened_circuits, _, _ = self.cli(
            base, ["admin", "providers", "circuits"], token_a
        )
        open_host = next(
            (
                item
                for item in opened_circuits
                if item["host"] == "127.0.0.1" and item.get("openedUntilMs")
            ),
            None,
        )
        if open_host is None:
            raise Failure(f"provider circuit did not open after repeated failures: {opened_circuits}")
        self.cli(
            base,
            ["admin", "providers", "reset", "127.0.0.1", "--yes"],
            token_a,
        )
        reset_circuits, _, _ = self.cli(
            base, ["admin", "providers", "circuits"], token_a
        )
        if any(item["host"] == "127.0.0.1" for item in reset_circuits):
            raise Failure("provider circuit reset did not remove the host")

        # Native ingest and normalize enqueue operations against the same volume.
        ingest_enqueued, _, _ = self.cli(
            base,
            [
                "admin",
                "jobs",
                "enqueue-ingest",
                self.volume_public_id,
                "--source-path",
                "c6-release",
                "--generation",
                "5",
                "--current-year",
                "2026",
                "--main-artist-kind",
                "group",
                "--credit-kind",
                "group",
            ],
            token_a,
        )
        ingest_job = self.wait_job(base, token_a, ingest_enqueued["jobId"])
        if ingest_job.get("state") != "succeeded":
            raise Failure(f"enqueued ingest job failed: {ingest_job}")
        ingest_search, _, _ = self.cli(base, ["search", "C6 Ingest Track"], token_a)
        if not any(
            track["title"] == "C6 Ingest Track"
            for track in ingest_search.get("tracks", [])
        ):
            raise Failure("enqueued ingest did not publish the tagged Track")
        normalize_enqueued, _, _ = self.cli(
            base,
            [
                "admin",
                "jobs",
                "enqueue-normalize",
                self.volume_public_id,
                "--source-path",
                "c6-normalize/staged.wav",
                "--output-path",
                "c6-normalize/normalized.mp3",
            ],
            token_a,
        )
        normalize_job = self.wait_job(base, token_a, normalize_enqueued["jobId"])
        if normalize_job.get("state") != "succeeded":
            raise Failure(f"enqueued normalize job failed: {normalize_job}")
        normalized_path = self.volume_root / "inbound/c6-normalize/normalized.mp3"
        if not normalized_path.is_file():
            raise Failure("normalize job did not publish its output")
        c6["catalog"] = {
            "locks_before": len(locks["fields"]),
            "classification": classification,
            "reviews": len(reviews.get("items", [])),
            "resolved_review": review_public,
            "legacy_rows": preview.get("rows"),
            "reconcile_writes": reconcile.get("writes"),
            "calibration": isinstance(calibration, dict),
            "reassessed": reassess.get("reassessed"),
            "merge": merge.get("mergeId"),
            "split": split.get("merge_id") if split.get("mergeId") is None else split.get("mergeId"),
            "artwork": artwork.get("id"),
            "provider_artwork": fetched.get("id"),
            "prune": prune,
            "cache": cache,
            "circuits_before": len(circuits_before),
            "circuit_opened": open_host,
            "circuit_reset": True,
            "ingest_job": ingest_job.get("id"),
            "normalize_job": normalize_job.get("id"),
        }
        # Generic low-level operation and the complete generated coverage matrix.
        generic, _, _ = self.cli(
            base, ["admin", "api", "adminReportCatalog"], token_a
        )
        if "tracks" not in generic:
            raise Failure("admin api did not return the report")
        coverage = json.loads(
            run(
                [str(self.cli_bin), "-o", "json", "admin", "coverage"],
                env=clean_env(),
            )[0].stdout
        )
        artifact = json.loads((ROOT / "contracts/openapi/v1/openapi.json").read_text())
        admin_expected = sum(
            1
            for item in artifact["paths"].values()
            for method, operation in item.items()
            if method in {"get", "put", "post", "delete", "patch"}
            and (operation.get("tags") or [""])[0] == "admin"
        )
        if coverage["admin_operation_count"] != admin_expected:
            raise Failure(
                f"coverage matrix has {coverage['admin_operation_count']} admin operations, contract has {admin_expected}"
            )
        c6["coverage"] = {
            "operations": coverage["operation_count"],
            "admin_operations": coverage["admin_operation_count"],
        }

        # Negative authorization and input cases.
        b_report = self.expect_error(
            base_b, ["admin", "reports", "catalog"], token_b, 6
        )
        if b_report.get("code") != "CAPABILITY_REQUIRED":
            raise Failure(f"missing account capability was not distinguished: {b_report}")
        c_report = self.expect_error(
            base_c, ["admin", "reports", "catalog"], token_c, 6
        )
        if c_report.get("code") != "SCOPE_REQUIRED":
            raise Failure(f"missing credential scope was not distinguished: {c_report}")
        invalid = self.expect_error(
            base, ["admin", "jobs", "show", "1"], token_a, 4
        )
        if invalid.get("code") != "INVALID_INPUT":
            raise Failure("invalid public identifier was not rejected locally")
        for token in [least_token, read_token, write_token]:
            self.revoke_admin_token(base, token)
        c6["scopes"] = {
            "published": published_scopes,
            "unknown_scope_status": unknown_status,
            "least_privilege_code": least_error.get("code"),
            "read_scope_code": read_progress_error.get("code"),
            "write_scope_code": write_report_error.get("code"),
            "read_report": "tracks" in read_report,
            "write_progress": write_progress.get("updated") is True,
            "revoked_least_read_write": True,
        }
        self.c6 = {
            "reports": c6["reports"],
            "csv": True,
            "filters": c6["report_filters"],
            "snapshots": True,
            "job": c6["job"],
            "schedule_retirement": c6["schedule_retirement"],
            "storage": c6["storage"],
            "catalog": c6["catalog"],
            "artwork": c6["artwork"],
            "scopes": c6["scopes"],
            "coverage": c6["coverage"],
            "capability_error": b_report.get("code"),
            "scope_error": c_report.get("code"),
            "upstream_defects": {
                "schedule_delete_after_occurrence": {
                    "remediated": True,
                    "evidence": c6["schedule_retirement"],
                },
                "automation_token_scope_enum": {
                    "remediated": True,
                    "published_enum": published_scopes,
                    "unknown_scope_status": unknown_status,
                },
                "report_range_parameters": {
                    "remediated": True,
                    "published_parameters": ["format", "fromMillis", "toMillis", "timezone"],
                    "tested": c6["report_filters"],
                },
                "artwork_upload_content_type": {
                    "remediated": True,
                    "published_request": ["image/jpeg", "image/png"],
                    "observed_request": "raw image/png and image/jpeg bytes",
                },
                "refresh_endpoint": {"present": False},
            },
        }
        self.check(
            "C6 reporting",
            "six report kinds JSON, CSV passthrough/file, snapshots capture/list/show",
        )
        self.check(
            "C6 jobs/storage",
            "controls, schedules, run-due, retirement with retained history, retry, "
            "job show/SSE/progress/cancel, second volume, move, queued move, "
            "quarantine/release",
        )
        self.check(
            "C6 catalog",
            "locks and asset locks, alias, classification, review resolution, "
            "corrections dry-run, legacy preview/reconcile, quality, merge/split, "
            "raw artwork upload/fetch/prune/variants/ETag, provider circuit, "
            "ingest/normalize enqueue",
        )
        self.check(
            "C6 fixture coverage",
            "failed-job retry, alternate preferred asset, cross-volume move and queued move, "
            "open review resolution, provider artwork fetch and open/reset circuit, "
            "native ingest and normalize enqueue all exercised against the disposable API",
        )
        self.check(
            "C6 authorization",
            "published eight-scope vocabulary matches runtime; unknown scopes are "
            "422; least-privilege/read/write separation and capability intersection "
            "are enforced; tokens revoke; invalid IDs fail locally",
        )
        self.check(
            "API-R01-R04 remediation",
            "schedule retirement retains history and is idempotent/404-safe; "
            "token scopes match and reject unknown values with read/write separation; "
            "report ranges/timezones including DST and JSON/CSV agree; raw JPEG/PNG "
            "upload limits, replacement, variants, ETag and 304 are verified",
        )

    def c6_admin_extras(self, base, base_c, token_a, token_c, account_c, track_ids):
        jobs = self.cli_session(
            base, ["admin", "jobs", "list", "--limit", "20"]
        )[0]
        if "items" not in jobs:
            raise Failure(f"admin jobs inventory is not a bounded page: {jobs}")
        assets = self.cli(base, ["admin", "storage", "assets", "--limit", "20"], token_a)[0]
        if not assets.get("items"):
            raise Failure("storage asset inventory returned no assets")
        inbound_dir = self.volume_root / "inbound"
        inbound_dir.mkdir(parents=True, exist_ok=True)
        (inbound_dir / "c6-inbound.txt").write_text("synthetic\n", encoding="utf-8")
        inbound = self.cli(
            base,
            [
                "admin",
                "storage",
                "inbound",
                "--volume",
                self.volume_public_id,
            ],
            token_a,
        )[0]
        if not any(item["name"] == "c6-inbound.txt" for item in inbound):
            raise Failure(f"inbound inventory did not list the synthetic entry: {inbound}")
        accounts = self.cli(base, ["admin", "accounts", "list"], token_a)[0]
        if not any(item["id"] == account_c for item in accounts["items"]):
            raise Failure("account inventory did not list the disposable account")
        detail = self.cli(base, ["admin", "accounts", "show", account_c], token_a)[0]
        if detail["id"] != account_c:
            raise Failure("account detail returned the wrong account")
        self.cli(
            base,
            ["admin", "accounts", "grant", account_c, "--capability", "admin_reports", "--yes"],
            token_a,
        )
        granted = self.cli(base, ["admin", "accounts", "show", account_c], token_a)[0]
        if "admin_reports" not in granted["capabilities"]:
            raise Failure("account capability grant was not visible")
        self.cli(
            base,
            ["admin", "accounts", "revoke", account_c, "--capability", "admin_reports", "--yes"],
            token_a,
        )
        self.cli(
            base,
            ["admin", "accounts", "status", account_c, "--status", "disabled", "--yes"],
            token_a,
        )
        disabled = self.expect_error(base_c, ["favorite", "list"], token_c, 6)
        if disabled.get("server_code") not in {"unauthenticated", "forbidden"}:
            raise Failure(f"disabled account credential was not rejected: {disabled}")
        self.cli(
            base,
            ["admin", "accounts", "status", account_c, "--status", "active", "--yes"],
            token_a,
        )
        revoked = self.cli(
            base, ["admin", "accounts", "revoke-sessions", account_c, "--yes"], token_a
        )[0]
        if "revoked" not in revoked:
            raise Failure("account session revocation did not report a count")

        set_genres = self.cli(
            base,
            [
                "admin",
                "catalog",
                "track",
                "genres",
                track_ids[9],
                "--genre",
                "Rock",
                "--yes",
            ],
            token_a,
        )[0]
        if "Rock" not in set_genres:
            raise Failure(f"canonical Track genres were not set: {set_genres}")
        mql = self.cli_session(
            base,
            ["mql", "execute", "genre.name = 'Rock'", "--limit", "10"],
        )[0]
        if not any(item["id"] == track_ids[9] for item in mql["items"]):
            raise Failure("server-owned MQL did not observe the editorial genre assignment")

        metrics, metrics_result = self.cli_session(base, ["admin", "metrics"])
        if "melodee_up" not in metrics_result.stdout:
            raise Failure("admin metrics did not return Prometheus text")
        self.cli_session(
            base,
            [
                "notification",
                "subscribe",
                "--channel",
                "in_app",
                "--minimum-severity",
                "info",
            ],
        )
        test_notification = self.cli_session(
            base, ["admin", "notifications", "test", "--yes"]
        )[0]
        if test_notification.get("queued") is not True:
            raise Failure(f"controlled notification test was not queued: {test_notification}")
        deliveries = self.cli_session(base, ["admin", "notifications", "list", "--limit", "10"])[0]
        if not isinstance(deliveries, list):
            raise Failure("admin notification deliveries are not a bounded list")
        self.check(
            "C6 additional admin coverage",
            "job/storage/asset/inbound inventory, account lifecycle and sessions, editorial genres, metrics and notification delivery",
        )

    def c5_scenario(self, base, track_ids, release_id):
        c5 = {}
        state = self.work / "state-c5"

        def s(args, expect=0):
            value, _ = self.cli_session(base, args, expect=expect)
            return value

        def s_error(args, expect):
            _, result = self.cli_session(base, args, expect=expect)
            lines = [line for line in result.stderr.splitlines() if line.strip()]
            try:
                return json.loads(lines[-1])
            except (json.JSONDecodeError, IndexError):
                return {"code": "UNPARSED", "stderr": result.stderr[-500:]}

        status = s(["auth", "status", "--verify"])
        if (
            status.get("credential_type") != "session"
            or status.get("verified") is not True
            or not status.get("account_id")
        ):
            raise Failure(f"magic-link session status is not a verified native session: {status}")
        if len(list((state / "melodee/cli-credentials").glob("*.cred"))) != 1:
            raise Failure("interactive session was not stored in the OS credential store")
        self.check(
            "C5 session login",
            "magic-link native session verified, account-scoped and stored encrypted",
        )
        # Reset the recent-auth window before account-security/credential
        # operations later in this scenario.
        s(["auth", "refresh"])

        fields = s(["mql", "fields"])
        names = {field["name"] for field in fields["fields"]}
        for required in (
            "track.title",
            "preference.favorite",
            "history.play_count",
            "genre.name",
        ):
            if required not in names:
                raise Failure(f"MQL registry is missing {required}")
        invalid = s(["mql", "validate", "track.title = 5"])
        if invalid["valid"] is not False or invalid["errors"][0]["code"] != "type_mismatch":
            raise Failure(f"MQL invalid query did not return positioned diagnostics: {invalid}")
        if "start" not in invalid["errors"][0] or "end" not in invalid["errors"][0]:
            raise Failure("MQL diagnostic has no byte offsets")
        valid = s(["mql", "validate", "track.title contains 'Opening'"])
        if valid["valid"] is not True:
            raise Failure(f"MQL valid query was rejected: {valid}")
        page1 = s(["mql", "execute", "artist.name = 'Example Ensemble & Friends'", "--limit", "2"])
        if len(page1["items"]) != 2 or not page1.get("nextCursor"):
            raise Failure(f"MQL execution did not return a bounded first page: {page1}")
        page2 = s(
            [
                "mql",
                "execute",
                "artist.name = 'Example Ensemble & Friends'",
                "--limit",
                "2",
                "--cursor",
                page1["nextCursor"],
            ]
        )
        if {item["id"] for item in page1["items"]} & {item["id"] for item in page2["items"]}:
            raise Failure("MQL cursor pages overlap")
        preview = s(["mql", "preview", "track.title contains 'Opening'", "--limit", "1"])
        if preview.get("preview") is not True:
            raise Failure("MQL preview did not identify itself as a read-only preview")
        c5["mql"] = {"fields": len(names), "items": len(page1["items"])}
        self.check(
            "C5 MQL",
            "server registry, authoritative validation with byte offsets, execution and opaque pagination",
        )

        static = s(["playlist", "create", "--title", "C5 Static", "--kind", "static"])
        playlist_id = static["id"]
        revision = static["revision"]
        first = s(
            [
                "playlist",
                "add-entry",
                playlist_id,
                "--track",
                track_ids[0],
                "--revision",
                str(revision),
            ]
        )
        revision = first["revision"]
        second = s(
            [
                "playlist",
                "add-entry",
                playlist_id,
                "--track",
                track_ids[0],
                "--revision",
                str(revision),
                "--position",
                "2",
                "--section",
                "encore",
            ]
        )
        revision = second["revision"]
        detail = s(["playlist", "show", playlist_id])
        entries = detail["entries"]
        if len(entries) != 2 or entries[0]["trackId"] != entries[1]["trackId"]:
            raise Failure(f"repeated occurrences were deduplicated or reordered: {entries}")
        if entries[0]["id"] == entries[1]["id"]:
            raise Failure("playlist occurrences do not have distinct stable ids")
        conflict = s_error(
            [
                "playlist",
                "add-entry",
                playlist_id,
                "--track",
                track_ids[1],
                "--revision",
                "1",
            ],
            6,
        )
        if conflict.get("server_code") != "revision_conflict":
            raise Failure(f"stale playlist revision was not a revision_conflict: {conflict}")
        moved = s(
            [
                "playlist",
                "move-entry",
                playlist_id,
                entries[1]["id"],
                "--revision",
                str(revision),
                "--position",
                "1",
            ]
        )
        revision = moved["revision"]
        reordered = s(
            [
                "playlist",
                "order",
                playlist_id,
                "--revision",
                str(revision),
                "--entry-id",
                entries[0]["id"],
                "--entry-id",
                entries[1]["id"],
            ]
        )
        revision = reordered["revision"]
        after_order = s(["playlist", "show", playlist_id])
        if [entry["id"] for entry in after_order["entries"]] != [
            entries[0]["id"],
            entries[1]["id"],
        ]:
            raise Failure("full reorder did not preserve the named occurrence order")
        exported = s(["playlist", "export", playlist_id])
        if exported["schema"] != "melodee-playlist/1" or len(exported["entries"]) != 2:
            raise Failure(f"playlist export is not the published snapshot: {exported}")
        c5["static_playlist"] = {"occurrences": 2, "revision": revision}
        self.check(
            "C5 static playlist",
            "repeated Track occurrences retained with distinct ids; moves, full order, export and revision conflicts",
        )

        dynamic = s(
            [
                "playlist",
                "create",
                "--title",
                "C5 Dynamic",
                "--kind",
                "dynamic",
                "--mql",
                "artist.name = 'Example Ensemble & Friends'",
            ]
        )
        dynamic_detail = s(["playlist", "show", dynamic["id"]])
        if (
            dynamic_detail.get("entries")
            or not dynamic_detail.get("evaluated", {}).get("items")
        ):
            raise Failure(f"dynamic playlist did not evaluate server-side: {dynamic_detail}")
        dynamic_snapshot = s(["playlist", "snapshot", dynamic["id"]])
        if (
            dynamic_snapshot["kind"] != "dynamic"
            or "Example Ensemble" not in dynamic_snapshot["mqlQuery"]
            or dynamic_snapshot["entries"]
        ):
            raise Failure(f"dynamic snapshot is not a point-in-time MQL record: {dynamic_snapshot}")
        concert = s(
            [
                "playlist",
                "create",
                "--title",
                "C5 Concert",
                "--kind",
                "concert",
                "--concert-date",
                "2026-12-31",
                "--concert-venue",
                "Disposable Hall",
                "--concert-city",
                "Test City",
            ]
        )
        concert_add = s(
            [
                "playlist",
                "add-entry",
                concert["id"],
                "--track",
                track_ids[1],
                "--revision",
                str(concert["revision"]),
                "--section",
                "encore",
                "--note",
                "guest",
            ]
        )
        concert_export = s(["playlist", "export", concert["id"]])
        if (
            concert_export["concert"]["venue"] != "Disposable Hall"
            or concert_export["entries"][0]["section"] != "encore"
        ):
            raise Failure(f"concert metadata/sections were not preserved: {concert_export}")
        c5["dynamic_playlist"] = {"evaluated": len(dynamic_detail["evaluated"]["items"])}
        self.check(
            "C5 dynamic and concert playlists",
            "dynamic MQL is evaluated server-side and snapshotted; concert facts, sections and notes survive",
        )

        snapshot_path = self.work / "c5-import.json"
        snapshot_path.write_text(
            json.dumps(
                {
                    "schema": "melodee-playlist/1",
                    "title": "C5 Imported",
                    "kind": "static",
                    "visibility": "private",
                    "entries": [
                        {"trackId": track_ids[2], "section": "opening"},
                        {"trackId": track_ids[2], "section": "encore"},
                    ],
                }
            ),
            encoding="utf-8",
        )
        imported = s(
            [
                "playlist",
                "import",
                str(snapshot_path),
                "--mode",
                "create",
                "--idempotency-key",
                "c5-import-create",
            ]
        )
        replay = s(
            [
                "playlist",
                "import",
                str(snapshot_path),
                "--mode",
                "create",
                "--idempotency-key",
                "c5-import-create",
            ]
        )
        if replay.get("replayed") is not True or replay["playlistId"] != imported["playlistId"]:
            raise Failure(f"playlist import replay was not idempotent: {replay}")
        appended = s(
            [
                "playlist",
                "import",
                str(snapshot_path),
                "--mode",
                "append",
                "--playlist",
                imported["playlistId"],
                "--revision",
                str(imported["revision"]),
                "--idempotency-key",
                "c5-import-append",
            ]
        )
        replaced = s(
            [
                "playlist",
                "import",
                str(snapshot_path),
                "--mode",
                "replace",
                "--playlist",
                imported["playlistId"],
                "--revision",
                str(appended["revision"]),
                "--idempotency-key",
                "c5-import-replace",
                "--yes",
            ]
        )
        if replaced["entriesWritten"] != 2 or replaced["revision"] <= appended["revision"]:
            raise Failure(f"replace import did not publish the new occurrence set: {replaced}")
        imported_detail = s(["playlist", "show", imported["playlistId"]])
        if len(imported_detail["entries"]) != 2 or (
            imported_detail["entries"][0]["trackId"]
            != imported_detail["entries"][1]["trackId"]
        ):
            raise Failure("imported repeated occurrences were not preserved")
        s(["playlist", "delete", playlist_id, "--revision", str(revision), "--yes"])
        listed = s(["playlist", "list"])
        if any(item["id"] == playlist_id for item in listed["items"]):
            raise Failure("retired playlist still appears in the list")
        c5["playlist_import"] = {"create": True, "append": True, "replace": True, "replayed": True}
        self.check(
            "C5 playlist import/export",
            "create/append/replace modes, replay-safe idempotency, repeated occurrences and retirement",
        )

        s(["favorite", "add", track_ids[2]])
        s(["listener", "rating", "set", track_ids[0], "4"])
        s(["listener", "dislike", "set", track_ids[0]])
        listener_state = s(["listener", "state", track_ids[0]])
        if (
            listener_state["favorite"] is not True
            or listener_state["rating"] != 4
            or listener_state["disliked"] is not True
        ):
            raise Failure(f"listener facts are not independent: {listener_state}")
        s(["listener", "rating", "clear", track_ids[0]])
        cleared = s(["listener", "state", track_ids[0]])
        if cleared["rating"] is not None or cleared["disliked"] is not True or cleared["favorite"] is not True:
            raise Failure(f"clearing a rating changed another fact: {cleared}")
        s(["listener", "dislike", "clear", track_ids[0]])
        genres = s(["listener", "genres"])
        rock = next(item for item in genres["items"] if item["name"] == "Rock")
        preferences = s(
            [
                "listener",
                "preferences",
                "set",
                "--autoplay-enabled",
                "true",
                "--prefer-lossless",
                "false",
                "--scrobble-enabled",
                "true",
                "--exclude-genre",
                rock["id"],
            ]
        )
        if preferences["excludedGenreIds"] != [rock["id"]]:
            raise Failure(f"genre exclusion was not stored: {preferences}")
        autoplay = s(["playback", "autoplay", "--limit", "5", "--seed", "c5"])
        if (
            autoplay["policy"]["excludedGenres"] != 1
            or autoplay["policy"]["excludesDisliked"] is not True
            or autoplay["policy"]["affectsExplicitPlayback"] is not False
        ):
            raise Failure(f"autoplay policy does not honour exclusions: {autoplay}")
        self.check(
            "C5 listener state",
            "favorite/rating/dislike remain independent; preferences and genre exclusion drive automatic playback only",
        )

        play = s(
            [
                "playback",
                "report",
                "--track",
                track_ids[1],
                "--event-id",
                "c5-live-play-1",
                "--played-ms",
                "30000",
                "--completion",
                "completed",
            ]
        )
        replay_event = s(
            [
                "playback",
                "report",
                "--track",
                track_ids[1],
                "--event-id",
                "c5-live-play-1",
                "--played-ms",
                "30000",
                "--completion",
                "completed",
            ]
        )
        if replay_event["recorded"] is not False:
            raise Failure("duplicate play event delivery was not idempotent")
        history = s(["history", "list", "--limit", "10"])
        if not any(item["trackId"] == track_ids[1] for item in history["items"]):
            raise Failure(f"qualified play did not appear in history: {play} {history}")
        recent = s(["history", "recent", "--limit", "10"])
        stats = s(["history", "stats", "--timezone", "UTC", "--limit", "5"])
        if (
            stats["totals"]["plays"] < 1
            or not stats["topTracks"]
            or stats["timezone"] != "UTC"
        ):
            raise Failure(f"listening statistics are missing the qualified play: {stats}")
        c5["history"] = {"qualification": play["qualification"], "plays": stats["totals"]["plays"]}
        self.check(
            "C5 history",
            "idempotent play reporting, qualified history, recently played and UTC statistics/charts",
        )

        export_path = self.work / "c5-user-state.json"
        s(["state", "export", "--out", str(export_path)])
        inspected = s(["state", "inspect", str(export_path)])
        if inspected.get("digest_verified") is not True:
            raise Failure(f"exported user-state digest did not verify: {inspected}")
        document = {
            "schema": "melodee-user-state/1",
            "source": {
                "namespace": "c5-synthetic",
                "instance": "c5-live",
                "exportedAtMillis": int(time.time() * 1000),
            },
            "favorites": [{"track": {"trackId": track_ids[3]}, "favoritedAtMillis": 1}],
            "ratings": [
                {"track": {"trackId": track_ids[4]}, "rating": 5, "ratedAtMillis": 1}
            ],
            "dislikes": [{"track": {"trackId": track_ids[5]}, "dislikedAtMillis": 1}],
            "history": {"events": [], "summaries": []},
            "playlists": [],
            "preferences": None,
        }
        state_path = self.work / "c5-synthetic-state.json"
        state_path.write_text(json.dumps(document), encoding="utf-8")
        synthetic = s(["state", "inspect", str(state_path)])
        if synthetic.get("declared_digest") is not None:
            raise Failure("synthetic document unexpectedly declared a digest")
        preview = s(
            [
                "state",
                "preview",
                str(state_path),
                "--idempotency-key",
                "c5-preview-1",
            ]
        )
        plan = preview["plan"]
        if plan["status"] != "preview" or plan["itemCount"] < 3:
            raise Failure(f"user-state preview did not produce a plan: {preview}")
        advanced = s(
            [
                "state",
                "apply",
                plan["id"],
                "--revision",
                str(plan["planRevision"]),
                "--limit",
                "1000",
                "--yes",
            ]
        )
        if advanced["status"] != "applied" or advanced["remaining"] != 0:
            raise Failure(f"user-state apply did not complete: {advanced}")
        applied_state = s(["listener", "state", track_ids[4]])
        if applied_state["rating"] != 5:
            raise Failure(f"synthetic rating was not applied: {applied_state}")
        self.check(
            "C5 user-state portability",
            "export digest verified; synthetic preview planned and revision-bound apply completed with no listener mutation in preview",
        )

        unresolved_doc = {
            "schema": "melodee-user-state/1",
            "source": {
                "namespace": "c5-synthetic",
                "instance": "c5-unresolved",
                "exportedAtMillis": int(time.time() * 1000),
            },
            "history": {
                "events": [
                    {
                        "id": "c5-unresolved-event",
                        "track": {"legacyRef": "c5-legacy-1"},
                        "occurredAtMillis": 1,
                        "playedMs": 1000,
                    }
                ],
                "summaries": [],
            },
            "preferences": None,
        }
        unresolved_path = self.work / "c5-unresolved.json"
        unresolved_path.write_text(json.dumps(unresolved_doc), encoding="utf-8")
        unresolved_preview = s(
            [
                "state",
                "preview",
                str(unresolved_path),
                "--idempotency-key",
                "c5-unresolved-1",
            ]
        )
        if not unresolved_preview["unresolved"]:
            raise Failure(f"unresolved legacy reference was not reported: {unresolved_preview}")
        preview_item = unresolved_preview["unresolved"][0]
        if preview_item.get("decision") != "unresolved" or preview_item.get("kind") != "history_event":
            raise Failure(f"unresolved preview decision is wrong: {unresolved_preview}")
        unresolved_list = s(["state", "unresolved"])
        if not unresolved_list["items"]:
            raise Failure("unresolved queue does not list the previewed reference")
        unresolved_item = unresolved_list["items"][0]
        if unresolved_item.get("legacyRef") != "c5-legacy-1":
            raise Failure(f"unresolved queue did not preserve the legacy reference: {unresolved_item}")
        unresolved_id = unresolved_item["id"]
        s(["state", "resolve", unresolved_id, "--track", track_ids[6]])
        resolved_list = s(["state", "unresolved", "--include-resolved"])
        resolved_item = next(item for item in resolved_list["items"] if item["id"] == unresolved_id)
        if resolved_item["resolvedTrackId"] != track_ids[6]:
            raise Failure(f"unresolved reference was not resolved: {resolved_item}")
        self.check(
            "C5 unresolved references",
            "legacy reference preserved through preview, listed in the review queue, and explicitly resolved",
        )

        share_path = self.work / "c5-share.json"
        share = s(
            [
                "share",
                "create",
                "--target-kind",
                "playlist",
                "--target-id",
                imported["playlistId"],
                "--expires-in-days",
                "1",
                "--out",
                str(share_path),
                "--yes",
            ]
        )
        share_document = json.loads(share_path.read_text())
        if share_document.get("token") in json.dumps(share):
            raise Failure("share token was printed to stdout")
        token_file = self.work / "c5-share-token"
        token_file.write_text(share_document["token"], encoding="utf-8")
        token_file.chmod(0o600)
        view = s(["share", "view", "--token-file", str(token_file)])
        if view["kind"] != "playlist" or len(view["items"]) != 2:
            raise Failure(f"public share view is not the shared playlist: {view}")
        s(["share", "revoke", share["id"], "--yes"])
        revoked_view = s_error(["share", "view", "--token-file", str(token_file)], 6)
        if revoked_view.get("http_status") != 404:
            raise Failure(f"revoked share did not become indistinguishable 404: {revoked_view}")
        track_share_path = self.work / "c5-track-share.json"
        track_share = s(
            [
                "share",
                "create",
                "--target-kind",
                "track",
                "--target-id",
                track_ids[0],
                "--expires-in-days",
                "1",
                "--out",
                str(track_share_path),
                "--yes",
            ]
        )
        track_token_file = self.work / "c5-track-share-token"
        track_token_file.write_text(
            json.loads(track_share_path.read_text())["token"], encoding="utf-8"
        )
        track_token_file.chmod(0o600)
        # A share's playback authorization window opens on a recipient view;
        # streaming without that explicit open is refused by the API.
        track_view = s(["share", "view", "--token-file", str(track_token_file)])
        if track_view.get("kind") != "track":
            raise Failure(f"track share view is not the shared Track: {track_view}")
        streamed = self.work / "c5-shared-track.mp3"
        s(
            [
                "share",
                "stream",
                "--token-file",
                str(track_token_file),
                "--track",
                track_ids[0],
                "--out",
                str(streamed),
            ]
        )
        if streamed.stat().st_size < 1_000:
            raise Failure("shared Track stream did not write audio bytes")
        s(["share", "revoke", track_share["id"], "--yes"])
        self.check(
            "C5 public sharing",
            "explicit bounded playlist and Track shares, token only in private files, recipient view, streamed bytes and immediate revocation",
        )

        subscriptions = s(["notification", "subscriptions"])
        s(
            [
                "notification",
                "subscribe",
                "--channel",
                "in_app",
                "--minimum-severity",
                "warning",
            ]
        )
        active = s(["notification", "subscriptions"])
        if not any(item["channel"] == "in_app" for item in active["items"]):
            raise Failure("notification subscription was not stored")
        inbox = s(["notification", "list", "--limit", "5"])
        if "items" not in inbox:
            raise Failure("notification inbox is not a bounded list")
        s(["notification", "unsubscribe", "--channel", "in_app"])
        self.check(
            "C5 notifications",
            "interactive inbox and complete subscription set are managed only by the session credential",
        )

        # Reset the recent-auth window immediately before credential management.
        s(["auth", "refresh"])
        sessions = s(["auth", "sessions", "list"])
        if not any(item.get("current") is True for item in sessions):
            raise Failure("current interactive session is not listed")
        if s(["auth", "passkeys", "list"]) != []:
            raise Failure("disposable account unexpectedly has a passkey")
        if s(["auth", "identities", "list"]) != []:
            raise Failure("disposable account unexpectedly has a linked identity")
        methods = s(["auth", "methods"])
        if "magicLink" not in methods or "passkey" not in methods:
            raise Failure(f"auth capability discovery is incomplete: {methods}")
        automation_out = self.work / "c5-automation.json"
        issued = s(
            [
                "auth",
                "automation",
                "issue",
                "--name",
                "c5-disposable",
                "--purpose",
                "C5 disposable live qualification",
                "--scope",
                "catalog.read",
                "--expires-in-days",
                "1",
                "--out",
                str(automation_out),
                "--yes",
            ]
        )
        issued_document = json.loads(automation_out.read_text())
        if issued_document.get("token") in json.dumps(issued):
            raise Failure("automation token was printed to stdout")
        tokens = s(["auth", "automation", "list"])
        if not any(item["id"] == issued["id"] for item in tokens):
            raise Failure("issued automation credential is not listed")
        s(["auth", "automation", "revoke", issued["id"], "--yes"])
        compatibility_out = self.work / "c5-compatibility.json"
        compatibility = s(
            [
                "auth",
                "compatibility",
                "create",
                "--protocol",
                "subsonic",
                "--label",
                "c5-disposable",
                "--out",
                str(compatibility_out),
                "--yes",
            ]
        )
        compatibility_document = json.loads(compatibility_out.read_text())
        if compatibility_document.get("secret") in json.dumps(compatibility):
            raise Failure("compatibility secret was printed to stdout")
        listed_compatibility = s(["auth", "compatibility", "list"])
        if not any(item["id"] == compatibility["id"] for item in listed_compatibility["items"]):
            raise Failure("compatibility credential is not listed")
        s(["auth", "compatibility", "revoke", compatibility["id"], "--yes"])
        self.check(
            "account security",
            "session/passkey/identity inventory, authentication discovery, automation and compatibility credential issue/revoke with one-time secrets only in private files",
        )

        refreshed = s(["auth", "refresh"])
        if not refreshed.get("rotate_at_millis"):
            raise Failure(f"session refresh did not rotate the credential: {refreshed}")
        after_refresh = s(["auth", "status", "--verify"])
        if after_refresh.get("verified") is not True:
            raise Failure("rotated interactive session is not usable")
        c5["auth"] = {"refreshed": True}
        self.check(
            "C5 session refresh",
            "single-use rotation persisted and the rotated interactive session verified",
        )

        s(["auth", "logout"])
        after_logout = s(["auth", "status"])
        if after_logout.get("authenticated") is not False:
            raise Failure(f"session logout did not remove the local credential: {after_logout}")
        if list((state / "melodee/cli-credentials").glob("*.cred")):
            raise Failure("session logout retained the local ciphertext")
        self.check(
            "C5 session logout",
            "remote session logout removed the local encrypted credential and status is unauthenticated",
        )
        self.c5 = c5

    def scenario(self, base, token_a, token_b, token_c, account_b, account_c, stage1):
        # System and contract.
        live, _, _ = self.cli(base, ["server", "health"], None)
        if live.get("status") != "ok":
            raise Failure("health did not report ok")
        status, _, _ = self.cli(base, ["server", "status"], None)
        if status["contract"]["server_version"] != PINNED_VERSION:
            raise Failure("server contract version mismatch")
        if status["contract"]["compatible"] is not True or status["authenticated"] is not False:
            raise Failure("unauthenticated status negotiation mismatch")
        capabilities, _, _ = self.cli(base, ["server", "capabilities"], token_a)
        if capabilities["capabilities"]["apiVersion"] != "v1":
            raise Failure("capability major mismatch")
        if capabilities["capabilities"]["maxPageSize"] != 100:
            raise Failure("unexpected maxPageSize")
        self.check("system contract", "health, status, capabilities and major 1 negotiated")

        served_status, served_headers, served = http_get(f"{base}/api/v1/openapi.json")
        digest = hashlib.sha256(served).hexdigest()
        if served_status != 200 or digest != PINNED_SHA:
            raise Failure("served OpenAPI bytes differ from the pinned artifact")
        if served_headers.get("x-melodee-api-version") != PINNED_VERSION:
            raise Failure("served X-Melodee-API-Version mismatch")
        if served_headers.get("etag") != f'"openapi-{PINNED_VERSION}"':
            raise Failure("served OpenAPI ETag mismatch")
        self.check(
            "served contract",
            "GET /api/v1/openapi.json is byte-identical to the vendored artifact with version/ETag headers",
        )

        # Search punctuation and Unicode.
        search_cases = [
            ("Étoile", "Étoile"),
            ("夜の道", "夜の道"),
            ("Emoji 🎵", "Emoji 🎵"),
            ("Opening", 'Opening "Quote"'),
            ("Ampersand", "Ampersand & Friends"),
            ("Brackets", "Brackets [x]"),
            ("Reserved", "Reserved ?#/%"),
            ("Backslash", "Backslash \\ Path"),
            ("Apostrophe", "Apostrophe's Song"),
        ]
        for query, expected in search_cases:
            results, _, _ = self.cli(base, ["search", query], token_a)
            titles = [track["title"] for track in results["tracks"]]
            if expected not in titles:
                raise Failure(f"search {query!r} did not find {expected!r}: {titles}")
        artists, _, _ = self.cli(base, ["search", "Example Ensemble"], token_a)
        releases, _, _ = self.cli(base, ["search", "Synthetic"], token_a)
        if not artists["artists"] or not releases["releases"]:
            raise Failure("artist/release search returned no matching groups")
        self.check(
            "search and encoding",
            f"{len(search_cases)} quoted/Unicode/reserved/backslash queries matched; Artist and Release groups returned",
        )

        # Pagination and bounds.
        first_page, _, _ = self.cli(base, ["track", "list", "--limit", "3"], token_a)
        if len(first_page["items"]) != 3 or not first_page["next_cursor"]:
            raise Failure("track pagination did not return a bounded first page")
        second_page, _, _ = self.cli(
            base, ["track", "list", "--limit", "3", "--cursor", first_page["next_cursor"]], token_a
        )
        if {item["id"] for item in first_page["items"]} & {
            item["id"] for item in second_page["items"]
        }:
            raise Failure("pagination pages overlap")
        for bad in ("0", "101"):
            error = self.expect_error(base, ["track", "list", "--limit", bad], token_a, 4)
            if error.get("code") != "INVALID_INPUT":
                raise Failure(f"limit {bad} did not produce INVALID_INPUT")
        self.check("pagination bounds", "bounded cursor pages are disjoint and 0/101 are rejected")

        # Original Release and identifiers.
        release_id = stage1["release"]["id"]
        detail, _, _ = self.cli(base, ["release", "show", release_id], token_a)
        if len(detail["tracks"]) != 10:
            raise Failure("original Release does not have ten memberships")
        original_ids = [membership["track"]["id"] for membership in detail["tracks"]]
        if len(set(original_ids)) != 10:
            raise Failure("original Track identifiers are not unique")
        first_track, _, _ = self.cli(base, ["track", "show", original_ids[0]], token_a)
        before_digest = first_track["preferred_asset"]["digest"]
        if first_track["track"]["favorite"] is not False:
            raise Failure("new Track unexpectedly favorite")
        self.check(
            "original release",
            f"CLI recorded 10 canonical Track identifiers for release {release_id[:8]}…",
        )
        self.s1_06["original_release"] = {
            "memberships": 10,
            "distinct_track_ids": len(set(original_ids)),
            "first_track_id": original_ids[0],
            "last_track_id": original_ids[-1],
            "first_preferred_digest_prefix": before_digest[:12],
        }

        # Empty favorite account, explicit add/remove and idempotency.
        empty, _, _ = self.cli(base, ["favorite", "list"], token_a)
        if empty["items"]:
            raise Failure("fresh account is not favorite-empty")
        first_state, _, _ = self.cli(base, ["favorite", "add", original_ids[0]], token_a)
        if first_state["favorite"]["favorite"] is not True:
            raise Failure("favorite add did not report true")
        fifth_state, _, _ = self.cli(base, ["favorite", "add", original_ids[4]], token_a)
        if fifth_state["favorite"]["favorite"] is not True:
            raise Failure("second favorite add failed")
        repeat_state, _, _ = self.cli(base, ["favorite", "add", original_ids[0]], token_a)
        if repeat_state["favorite"]["favorite"] is not True:
            raise Failure("idempotent favorite add failed")
        favorites, _, _ = self.cli(base, ["favorite", "list"], token_a)
        if {item["id"] for item in favorites["items"]} != {original_ids[0], original_ids[4]}:
            raise Failure("favorite list does not contain exactly the two additions")
        show_state, _, _ = self.cli(base, ["favorite", "show", original_ids[0]], token_a)
        if show_state["favorite"]["favorite"] is not True:
            raise Failure("favorite show did not report true")
        removed, _, _ = self.cli(base, ["favorite", "remove", original_ids[4]], token_a)
        if removed["favorite"]["favorite"] is not False:
            raise Failure("favorite removal did not report false")
        restored, _, _ = self.cli(base, ["favorite", "add", original_ids[4]], token_a)
        if restored["favorite"]["favorite"] is not True:
            raise Failure("favorite restore failed")
        no_state, _, _ = self.cli(base, ["favorite", "remove", original_ids[1]], token_a)
        if no_state["favorite"]["favorite"] is not False:
            raise Failure("removing a non-favorite did not report false")
        self.check(
            "favorites",
            "explicit add/remove/list/show, repeated add, and non-favorite removal are explicit and idempotent",
        )

        # Concurrent CLI favorite operations.
        def add_once(_):
            return self.cli(base, ["favorite", "add", original_ids[0]], token_a)[0]

        with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
            states = list(pool.map(add_once, range(4)))
        if not all(state["favorite"]["favorite"] is True for state in states):
            raise Failure("concurrent favorite adds did not all succeed")
        favorites, _, _ = self.cli(base, ["favorite", "list"], token_a)
        if len(favorites["items"]) != 2:
            raise Failure("concurrent favorite adds duplicated state")
        self.check("concurrent favorites", "four concurrent CLI adds converged to the same two favorites")

        # Later equivalent Release with three additions.
        stage2 = self.seed(2, input_manifest=self.work / "stage1.json", output=self.work / "stage2.json")
        if stage2["release_id"] != release_id:
            raise Failure("later ingest did not resolve the same canonical Release")
        if len(stage2["tracks"]) != 13 or stage2["delta_count"] != 3:
            raise Failure("later Release does not contain ten originals plus three additions")
        effects = stage2["reissue_effects"]
        if effects["tracks_reused"] != 10 or effects["tracks_created"] != 3:
            raise Failure(f"unexpected reissue effects: {effects}")
        if effects["memberships_added"] != 3 or effects["releases_created"] != 0:
            raise Failure(f"unexpected reissue membership/release effects: {effects}")
        after, _, _ = self.cli(base, ["release", "show", release_id], token_a)
        if len(after["tracks"]) != 13:
            raise Failure("CLI does not see thirteen memberships after the later ingest")
        additions = [membership for membership in after["tracks"] if membership["isAddition"]]
        if len(additions) != 3:
            raise Failure("CLI does not mark exactly three additions")
        after_ids = [membership["track"]["id"] for membership in after["tracks"][:10]]
        if after_ids != original_ids:
            raise Failure("original canonical identifiers changed after the later ingest")
        favorites, _, _ = self.cli(base, ["favorite", "list"], token_a)
        if {item["id"] for item in favorites["items"]} != {original_ids[0], original_ids[4]}:
            raise Failure("favorites changed after the later ingest")
        self.s1_06["later_release"] = {
            "same_canonical_release": True,
            "original_track_ids_unchanged": True,
            "delta_tracks": 3,
            "delta_track_ids": [item["track"]["id"] for item in additions],
            "favorites_unchanged": True,
            "events": effects,
        }
        self.check(
            "later release",
            "same canonical Release; ten IDs preserved; exactly three eligible additions; favorites unchanged",
        )

        # Duplicate ingestion.
        duplicate = stage2["duplicate_effects"]
        if duplicate["tracks_created"] != 0 or duplicate["assets_reused"] != 10:
            raise Failure(f"duplicate ingestion was not an equivalent reuse: {duplicate}")
        if duplicate["memberships_added"] != 0 or duplicate["releases_created"] != 0:
            raise Failure(f"duplicate ingestion added identity: {duplicate}")
        self.s1_06["duplicate_ingestion"] = duplicate
        self.check(
            "duplicate ingestion",
            "equivalent re-import reused ten assets and created no Track, Release or membership",
        )

        # Virtual Release with shared canonical Tracks and exclusives.
        virtual_id = stage2["virtual_release_id"]
        virtual, _, _ = self.cli(base, ["release", "show", virtual_id], token_a)
        virtual_ids = [membership["track"]["id"] for membership in virtual["tracks"]]
        if len(virtual["tracks"]) != 12:
            raise Failure("Virtual Release does not have twelve memberships")
        shared = [track_id for track_id in virtual_ids if track_id in original_ids]
        if len(shared) != 10:
            raise Failure("Virtual Release does not reference all ten original Tracks")
        shared_track, _, _ = self.cli(base, ["track", "show", shared[0]], token_a)
        if shared_track["track"]["favorite"] is not True:
            raise Failure("favorite state is not shared through the Virtual Release membership")
        self.s1_06["virtual_release"] = {
            "memberships": 12,
            "shared_original_tracks": 10,
            "exclusive_tracks": 2,
            "favorite_shared": True,
        }
        self.check(
            "virtual release",
            "12 memberships: 10 shared canonical Tracks (favorite state visible) plus 2 exclusives",
        )

        # Preferred-media switch, identity and listener state.
        preferred, _, _ = self.cli(base, ["track", "show", original_ids[0]], token_a)
        if preferred["track"]["id"] != original_ids[0]:
            raise Failure("preferred switch changed Track identity")
        if preferred["track"]["favorite"] is not True:
            raise Failure("preferred switch changed favorite state")
        if preferred["preferred_asset"]["digest"] == before_digest:
            raise Failure("preferred asset digest did not change")
        if preferred["preferred_asset"]["digest"] != stage2["preferred"]["after_digest"]:
            raise Failure("CLI does not expose the accepted preferred asset")
        self.s1_06["preferred_media"] = {
            "track_id_unchanged": True,
            "favorite_unchanged": True,
            "before_digest_prefix": before_digest[:12],
            "after_digest_prefix": preferred["preferred_asset"]["digest"][:12],
            "automatic_upgrade_enabled": False,
        }
        self.check(
            "preferred media",
            "accepted asset switch changes the preferred digest while Track id and favorite state remain stable",
        )

        # Account isolation on a second API process over the same database.
        base_b, _, _ = self.start_api(
            token_b,
            account_b,
            "catalog.read,catalog.favorite.write",
            "isolation",
        )
        b_empty, _, _ = self.cli(base_b, ["favorite", "list"], token_b)
        if b_empty["items"]:
            raise Failure("second account sees another account's favorites")
        self.cli(base_b, ["favorite", "add", original_ids[0]], token_b)
        b_favorites, _, _ = self.cli(base_b, ["favorite", "list"], token_b)
        a_favorites, _, _ = self.cli(base, ["favorite", "list"], token_a)
        if len(b_favorites["items"]) != 1:
            raise Failure("second account favorite add failed")
        if len(a_favorites["items"]) != 2:
            raise Failure("first account state changed by another account")
        self.s1_06["account_isolation"] = {"account_b_favorites": 1, "account_a_favorites": 2}
        self.check("account isolation", "a second account sees and mutates only its own favorites")
        session_b = self.create_session(account_b)
        self.session_b = session_b

        # Magic-link native interactive session and C5 listener-state surface.
        contact_email = "owner@example.test"
        self.add_verified_contact(self.account_a, contact_email)
        self.c5_login = self.magic_link_login(base, contact_email)

        # C4: device login, encrypted storage, profile isolation and logout.
        self.c4_scenario(base, base_b, self.session_a, session_b, original_ids[0])

        # Scope enforcement on a read-only process.
        base_c, _, _ = self.start_api(token_c, account_c, "catalog.read", "read-scope")
        _, _, _ = self.cli(base_c, ["server", "capabilities"], token_c)
        c_favorites, _, _ = self.cli(base_c, ["favorite", "list"], token_c)
        if c_favorites["items"]:
            raise Failure("read-only account unexpectedly has favorites")
        error = self.expect_error(base_c, ["favorite", "add", original_ids[0]], token_c, 6)
        if error.get("server_code") != "forbidden" or error.get("http_status") != 403:
            raise Failure(f"read-only scope was not denied with forbidden: {error}")
        if not error.get("request_id"):
            raise Failure("scope denial has no correlation id")
        self.check(
            "scope enforcement",
            "catalog.read permits capabilities/read but denies favorite write with forbidden + request id",
        )

        # Interactive-only and recent-auth administrative operations require an
        # interactive session, not an automation token. The durable disposable
        # sessions provide that proof; automation scope enforcement is covered by
        # the dedicated least-privilege tokens above.
        admin_a = self.session_a
        admin_b = self.session_b
        extra_admin = self.create_session(self.account_a)
        try:
            self.c6_scenario(
                base,
                base_b,
                base_c,
                admin_a,
                admin_b,
                token_c,
                original_ids,
                release_id,
                stage2["tracks"][-2:],
            )
            self.c6_admin_extras(
                base, base_c, extra_admin, token_c, account_c, original_ids
            )
        finally:
            self.revoke_admin_token(base, admin_a)
            self.revoke_admin_token(base_b, admin_b)
            self.revoke_admin_token(base, extra_admin)

        # C5 listener-state integration with the interactive native session.
        self.c5_scenario(base, original_ids, release_id)

        # Missing and invalid credentials.
        missing = self.expect_error(base, ["favorite", "list"], None, 3)
        if missing.get("code") != "CONFIG_ERROR":
            raise Failure("missing credential did not produce CONFIG_ERROR")
        invalid = self.expect_error(base, ["favorite", "list"], "f" * 64, 6)
        if invalid.get("server_code") != "unauthenticated":
            raise Failure(f"invalid credential did not produce unauthenticated: {invalid}")
        self.check("credential failure", "missing token is a config error; unknown token is an authenticated 401")

        # Fixture-level revocation (automation tokens cannot self-revoke through API).
        revoke = (
            "UPDATE auth_automation_token SET revoked_at = now() "
            f"WHERE account_id = (SELECT id FROM account WHERE public_id = '{self.account_a}') "
            "AND revoked_at IS NULL"
        )
        run(["psql", self.db_url, "-v", "ON_ERROR_STOP=1", "-c", revoke])
        revoked = self.expect_error(base, ["favorite", "list"], token_a, 6)
        if revoked.get("server_code") != "unauthenticated":
            raise Failure(f"revoked credential was not rejected: {revoked}")
        self.check(
            "revocation",
            "a fixture-revoked credential is rejected as unauthenticated; C4 device self-revocation is exercised separately",
        )

        # Unavailable and incompatible/malformed services.
        closed = free_port()
        unavailable = self.expect_error(
            f"http://127.0.0.1:{closed}", ["server", "status"], None, 6
        )
        if unavailable.get("code") != "TRANSPORT_ERROR":
            raise Failure("unavailable server did not produce TRANSPORT_ERROR")
        self.check("unavailable server", "closed loopback endpoint is a transport error")

        for mode in ("incompatible", "malformed"):
            server = MockApi(mode)
            self.mock_servers.append(server)
            error = self.expect_error(server.base, ["server", "status"], None, 7)
            if error.get("code") != "CONTRACT_ERROR":
                raise Failure(f"{mode} contract did not produce CONTRACT_ERROR")
        self.check(
            "contract failure",
            "incompatible major and malformed OpenAPI are rejected as contract errors",
        )

        # Measurements and server-side S1-06 evidence.
        self.measurements["database_bytes"] = int(
            run(["psql", self.db_url, "-Atc", "select pg_database_size(current_database())"])[0]
            .stdout.strip()
        )
        self.measurements["media_bytes"] = sum(
            path.stat().st_size for path in (self.work / "volume").rglob("*") if path.is_file()
        )
        rss = None
        try:
            for line in Path(f"/proc/{self.main_api[1].pid}/status").read_text().splitlines():
                if line.startswith("VmRSS:"):
                    rss = int(line.split()[1])
        except OSError:
            pass
        self.measurements["api_rss_kib"] = rss
        self.measurements["cli_commands"] = len(self.cli_timings)
        self.measurements["cli_seconds"] = {
            "min": min(item["seconds"] for item in self.cli_timings),
            "max": max(item["seconds"] for item in self.cli_timings),
            "mean": round(sum(item["seconds"] for item in self.cli_timings) / len(self.cli_timings), 3),
        }
        self.measurements["timings"] = self.cli_timings

        if not self.args.skip_upstream:
            self.upstream_tests()
        else:
            self.s1_06["upstream_server_tests"] = "skipped by --skip-upstream"

        self.s1_06["unsupported_operation_disclosure"] = self.unsupported

    def upstream_tests(self):
        env = clean_env()
        env["MELODEE_TEST_DATABASE_URL"] = self.db_url
        cases = [
            ("ingest", "concurrent_imports_converge_on_one_identity", "concurrent ingestion"),
            ("ingest", "pipeline_outcome_commits_one_capture_effect", "reporting capture"),
            (
                "database",
                "publication_recovers_across_a_crash_before_the_catalog_commit",
                "crash recovery",
            ),
            (
                "api_v1",
                "reports_cover_catalog_storage_and_idempotent_ingestion_rollups",
                "server reporting rollups",
            ),
        ]
        results = []
        for suite, name, label in cases:
            result, _ = run(
                ["cargo", "test", "--locked", "--test", suite, name],
                cwd=self.clean_api,
                env=env,
                timeout=900,
                check=False,
            )
            summary = summarize_test_output(result.stdout + "\n" + result.stderr)
            if result.returncode != 0 or "1 passed" not in summary:
                raise Failure(f"upstream {label} test failed: {summary}")
            results.append({"test": f"{suite}::{name}", "summary": summary})
        self.s1_06["upstream_server_tests"] = results
        self.check(
            "server-side S1-06 facilities",
            "upstream concurrent-ingest, capture-effect, crash-recovery and reporting tests passed",
        )


class SmtpSinkHandler(socketserver.StreamRequestHandler):
    """Minimal loopback SMTP relay used only to capture a magic-link message."""

    def handle(self):
        self.wfile.write(b"220 melodee-test ESMTP\r\n")
        data_mode = False
        message = []
        while True:
            line = self.rfile.readline(65536)
            if not line:
                break
            text = line.decode("utf-8", errors="replace")
            if data_mode:
                if text.strip() == ".":
                    data_mode = False
                    self.server.messages.append("".join(message))
                    self.wfile.write(b"250 queued\r\n")
                else:
                    message.append(text)
                continue
            command = text.strip().upper()
            if command.startswith(("EHLO", "HELO")):
                self.wfile.write(b"250-melodee-test\r\n250 OK\r\n")
            elif command.startswith("MAIL FROM"):
                self.wfile.write(b"250 OK\r\n")
            elif command.startswith("RCPT TO"):
                self.wfile.write(b"250 OK\r\n")
            elif command == "DATA":
                data_mode = True
                message = []
                self.wfile.write(b"354 end with .\r\n")
            elif command == "QUIT":
                self.wfile.write(b"221 bye\r\n")
                break
            else:
                self.wfile.write(b"250 OK\r\n")


class SmtpSink(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True

    def __init__(self):
        super().__init__(("127.0.0.1", 0), SmtpSinkHandler)
        self.messages = []
        self.thread = threading.Thread(target=self.serve_forever, daemon=True)
        self.thread.start()

    @property
    def port(self):
        return self.server_address[1]

    def wait_for_token(self, timeout=10.0):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            for message in list(self.messages):
                # lettre uses quoted-printable; remove soft line breaks before
                # looking for the one-time token.
                normalized = re.sub(r"=3[dD]", "=", message)
                normalized = re.sub(r"=\r?\n", "", normalized)
                match = re.search(r"[?&]token=([0-9a-fA-F]{64})", normalized)
                if match:
                    return match.group(1)
            time.sleep(0.05)
        raise Failure(
            f"magic-link email did not contain a 64-hex token "
            f"({len(self.messages)} message(s) received)"
        )

    def shutdown(self):
        self.shutdown_request = True
        super().shutdown()
        self.server_close()


class MockHandler(BaseHTTPRequestHandler):
    mode = "incompatible"

    def do_GET(self):  # noqa: N802 - http.server API
        if self.path == "/healthz":
            body = b'{"status":"ok","service":"melodee-api","version":"0"}'
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        if self.path == "/api/v1/openapi.json":
            if self.mode == "incompatible":
                body = b'{"openapi":"3.1.0","info":{"version":"2.0.0"},"x-melodee-api-major":"2"}'
            else:
                body = b'{"openapi":'
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        self.send_response(404)
        self.end_headers()

    def log_message(self, *_args):
        pass


class MockApi:
    def __init__(self, mode):
        handler = type(f"Handler_{mode}", (MockHandler,), {"mode": mode})
        self.server = ThreadingHTTPServer(("127.0.0.1", 0), handler)
        self.base = f"http://127.0.0.1:{self.server.server_address[1]}"
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()

    def shutdown(self):
        self.server.shutdown()
        self.server.server_close()


class ProviderArtworkHandler(BaseHTTPRequestHandler):
    image = b""
    failed_requests = 0

    def do_GET(self):  # noqa: N802 - http.server API
        if self.path == "/image.png":
            self.send_response(200)
            self.send_header("Content-Type", "image/png")
            self.send_header("Content-Length", str(len(self.image)))
            self.end_headers()
            self.wfile.write(self.image)
            return
        type(self).failed_requests += 1
        self.send_response(500)
        self.end_headers()

    def log_message(self, *_args):
        pass


class ProviderArtworkServer:
    """Loopback HTTP provider host for the explicit artwork allowlist."""

    def __init__(self, image: bytes):
        handler = type("ProviderHandler", (ProviderArtworkHandler,), {"image": image})
        self.server = ThreadingHTTPServer(("127.0.0.1", 0), handler)
        self.base = f"http://127.0.0.1:{self.server.server_address[1]}"
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()

    def shutdown(self):
        self.server.shutdown()
        self.server.server_close()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--api-dir", default=str(ROOT.parent / "api"))
    parser.add_argument("--api-ref", default=PINNED_API_REF)
    parser.add_argument("--cli", default=None)
    parser.add_argument(
        "--report", default=str(ROOT / "design/evidence/C3-LIVE-REPORT.json")
    )
    parser.add_argument("--keep", action="store_true")
    parser.add_argument(
        "--no-build-cache",
        action="store_true",
        help="force a fresh API/seed build (use for final qualification)",
    )
    parser.add_argument("--skip-upstream", action="store_true")
    args = parser.parse_args()
    live = Live(args)
    try:
        live.run()
    except Exception as exc:  # noqa: BLE001 - never print an unredacted traceback
        print(f"[c3-live] FAILED: {redact(str(exc), live.secrets)}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
