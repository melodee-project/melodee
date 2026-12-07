#!/usr/bin/env python3
"""Disposable external-PostgreSQL integration harness.

Runs Melodee's real API binary against throwaway PostgreSQL 17 and 18 servers
started with Docker. It exercises external preflight, migrations, runtime grants,
readiness, administrator bootstrap, a representative unauthenticated API route,
restart, database backup and restore into a second database.

This is a qualification harness, not the ordinary unit suite and not a production
deployment. It never connects to an existing server, uses synthetic credentials
and removes its own containers, databases and temporary directories on exit.

    python3 scripts/external_db_test.py --api-binary api/target/debug/melodee-api
    python3 scripts/external_db_test.py --versions 17 18 --keep

Requirements: Docker, the API binary built from this repository, and the
PostgreSQL server/client images listed by --pg17-image/--pg18-image.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import secrets
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import recovery  # noqa: E402
import system  # noqa: E402


class HarnessError(Exception):
    pass


def out(message: str = "") -> None:
    print(message, flush=True)


def step(message: str) -> None:
    print(f"\n==> {message}", flush=True)


def docker(*args: str, check: bool = True, input_bytes: bytes | None = None,
           capture: bool = True) -> subprocess.CompletedProcess:
    result = subprocess.run(["docker", *args], input=input_bytes, capture_output=capture,
                            text=input_bytes is None, check=False)
    if check and result.returncode != 0:
        detail = result.stderr if isinstance(result.stderr, str) else b""
        raise HarnessError(f"docker {' '.join(args[:3])} failed: "
                           f"{(detail or '').strip().splitlines()[-1] if detail else 'no output'}")
    return result


def free_port() -> int:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return int(sock.getsockname()[1])


class ExternalServer:
    def __init__(self, version: str, image: str, name: str):
        self.version = version
        self.image = image
        self.name = name
        self.port = 0
        self.password = secrets.token_hex(24)
        self.directory = Path(tempfile.mkdtemp(prefix=f"melodee-external-{version}-"))
        self.host_library = self.directory / "library"
        self.host_library.mkdir(mode=0o700)
        self.admin_url = ""
        self.app_url = ""

    def start(self) -> None:
        step(f"PostgreSQL {self.version}: starting disposable server")
        docker("run", "-d", "--name", self.name, "-e", "POSTGRES_PASSWORD=" + self.password,
               "-e", "POSTGRES_USER=postgres", "-p", "0.0.0.0::5432", self.image,
               capture=True)
        deadline = time.time() + 90
        while time.time() < deadline:
            result = docker("exec", self.name, "pg_isready", "-U", "postgres", check=False)
            if result.returncode == 0:
                break
            time.sleep(1)
        else:
            raise HarnessError(f"PostgreSQL {self.version} did not become ready")
        mapping = docker("port", self.name, "5432/tcp").stdout.strip()
        self.port = int(mapping.rsplit(":", 1)[1])
        self.admin_url = f"postgres://melodee_owner:owner-{self.password}@127.0.0.1:{self.port}/melodee_ext"
        self.app_url = f"postgres://melodee_app:app-{self.password}@127.0.0.1:{self.port}/melodee_ext"
        self.psql("postgres", f"""
CREATE ROLE melodee_owner LOGIN PASSWORD 'owner-{self.password}';
CREATE ROLE melodee_app LOGIN PASSWORD 'app-{self.password}'
  NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
""")
        self.psql("postgres", "CREATE DATABASE melodee_ext OWNER melodee_owner;")
        self.psql("postgres", "GRANT CONNECT, TEMPORARY ON DATABASE melodee_ext TO melodee_app;")
        self.psql("melodee_ext", "GRANT USAGE ON SCHEMA public TO melodee_app;")
        out(f"PASS PostgreSQL {self.version} server is disposable and external "
            f"(127.0.0.1:{self.port})")

    def psql(self, database: str, sql: str, *, user: str = "postgres") -> str:
        # SQL (including synthetic role passwords) travels on stdin, never argv.
        result = docker("exec", "-i", self.name, "psql", "-U", user, "-d", database,
                        "-v", "ON_ERROR_STOP=1", "-tA", "-f", "-",
                        input_bytes=sql.encode("utf-8"), capture=True)
        output = result.stdout
        return output.decode("utf-8", "replace").strip() if isinstance(output, bytes) else output.strip()

    def stop(self) -> None:
        if getattr(self, "keep", False):
            out(f"KEEP: {self.name} (port {self.port}) and {self.directory}")
            return
        docker("rm", "-f", self.name, check=False)
        import shutil
        shutil.rmtree(self.directory, ignore_errors=True)


def run_api(binary: Path, arguments: list[str], env: dict[str, str], *,
            check: bool = True, capture: bool = True) -> subprocess.CompletedProcess:
    environment = {k: v for k, v in os.environ.items() if not k.startswith("MELODEE_")}
    environment.update(env)
    result = subprocess.run([str(binary), *arguments], env=environment, cwd=str(ROOT),
                            capture_output=capture, text=True, check=False)
    if check and result.returncode != 0:
        detail = ((result.stdout or "") + (result.stderr or "")).strip()
        raise HarnessError(f"melodee-api {' '.join(arguments)} failed: "
                           f"{detail.splitlines()[-1] if detail else 'no output'}")
    return result


def http_status(url: str) -> int | None:
    try:
        with urllib.request.urlopen(url, timeout=45) as response:
            return response.status
    except urllib.error.HTTPError as error:
        return error.code
    except (urllib.error.URLError, TimeoutError, ConnectionError):
        return None


def wait_http(url: str, timeout: int = 60) -> str:
    deadline = time.time() + timeout
    last = ""
    while time.time() < deadline:
        try:
            with urllib.request.urlopen(url, timeout=3) as response:
                return response.read().decode("utf-8", "replace")
        except urllib.error.HTTPError as error:
            last = f"HTTP {error.code}: {error.read().decode('utf-8', 'replace')[:200]}"
            time.sleep(1)
        except (urllib.error.URLError, TimeoutError, ConnectionError) as error:
            last = str(error)
            time.sleep(1)
    raise HarnessError(f"{url} did not become reachable: {last}")


def expect_failure(binary: Path, arguments: list[str], env: dict[str, str], label: str) -> None:
    result = run_api(binary, arguments, env, check=False)
    if result.returncode == 0:
        raise HarnessError(f"expected {label} to fail, but it succeeded")
    return


def exercise(server: ExternalServer, binary: Path, run: str, client_image: str,
             incompatible_client_image: str) -> None:
    values = {
        "MELODEE_DATABASE_MODE": "external",
        "MELODEE_DB_ADMIN_URL": server.admin_url,
        "MELODEE_DB_APP_URL": server.app_url,
        "MELODEE_DB_CLIENT_IMAGE": client_image,
        "MELODEE_DB_TLS_CA_PATH": str(server.directory / "ca"),
        "MELODEE_POSTGRES_IMAGE": client_image,
        "MELODEE_APP_DB_PASSWORD": "a" * 64,
        "MELODEE_DB_PASSWORD": "b" * 64,
    }
    (server.directory / "ca").mkdir(mode=0o700)
    step(f"PostgreSQL {server.version}: db preflight, migrations and grants")
    migration = run_api(binary, ["db", "preflight", "--role", "migration"],
                        {"MELODEE_DATABASE_URL": server.admin_url})
    if f"server_major: {server.version}" not in migration.stdout:
        raise HarnessError("preflight did not report the expected server major")
    out(f"PASS PostgreSQL {server.version} migration preflight")
    expect_failure(binary, ["db", "preflight", "--role", "migration"],
                   {"MELODEE_DATABASE_URL": server.admin_url.replace("owner-", "wrong-")},
                   "invalid credentials")
    expect_failure(binary, ["db", "preflight", "--role", "migration"],
                   {"MELODEE_DATABASE_URL": (f"postgres://melodee_owner:owner-{server.password}"
                                             f"@127.0.0.1:{server.port}/missing_database")},
                   "nonexistent database")
    server.psql("postgres", f"""
CREATE ROLE melodee_weak LOGIN PASSWORD 'weak-{server.password}';
""")
    server.psql("postgres", "GRANT CONNECT ON DATABASE melodee_ext TO melodee_weak;")
    weak_url = (f"postgres://melodee_weak:weak-{server.password}@127.0.0.1:"
                f"{server.port}/melodee_ext")
    expect_failure(binary, ["db", "preflight", "--role", "migration"],
                   {"MELODEE_DATABASE_URL": weak_url}, "insufficient migration privileges")
    run_api(binary, ["migrate"], {"MELODEE_DATABASE_URL": server.admin_url})
    run_api(binary, ["migrate", "--check", "--require-current"],
            {"MELODEE_DATABASE_URL": server.admin_url})
    system.grant_external_runtime_role(values)
    runtime = run_api(binary, ["db", "preflight", "--role", "runtime"],
                      {"MELODEE_DATABASE_URL": server.app_url})
    if "inaccessible_public_tables: 0" not in runtime.stdout:
        raise HarnessError("runtime preflight reported inaccessible tables")
    out(f"PASS PostgreSQL {server.version} migrations, grants and runtime preflight")

    step(f"PostgreSQL {server.version}: storage registration and readiness")
    run_api(binary, ["storage", "init", "--name", "Library", "--kind", "local",
                     "--mount", str(server.host_library)],
            {"MELODEE_DATABASE_URL": server.admin_url})
    bootstrap = run_api(binary, ["bootstrap", "--name", "Harness Administrator"],
                        {"MELODEE_DATABASE_URL": server.admin_url,
                         "MELODEE_PUBLIC_BASE_URL": "https://music.example.test"})
    match = re.search(r'\{"code":"([0-9a-f]+)"\}', bootstrap.stdout or "")
    challenge = match.group(1) if match else None
    if not challenge:
        raise HarnessError("bootstrap did not produce a one-time challenge "
                           f"(stdout bytes={len(bootstrap.stdout or '')}, "
                           f"stderr tail={(bootstrap.stderr or '').strip()[-160:]})")
    out("PASS administrator bootstrap challenge created (value not printed)")

    port = free_port()
    env = {
        "MELODEE_DATABASE_URL": server.app_url,
        "MELODEE_HTTP_BIND": f"127.0.0.1:{port}",
        "MELODEE_PUBLIC_BASE_URL": "https://music.example.test",
        "MELODEE_WEBAUTHN_RP_ID": "music.example.test",
        "MELODEE_WEBAUTHN_ORIGIN": "https://music.example.test",
        "MELODEE_LOG_FORMAT": "text",
    }
    environment = {k: v for k, v in os.environ.items() if not k.startswith("MELODEE_")}
    environment.update(env)
    process = subprocess.Popen([str(binary), "serve"], env=environment, cwd=str(ROOT),
                               stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
    try:
        ready = wait_http(f"http://127.0.0.1:{port}/readyz")
        if '"status":"ready"' not in ready:
            raise HarnessError(f"readiness did not report ready: {ready}")
        health = wait_http(f"http://127.0.0.1:{port}/healthz")
        if '"status":"ok"' not in health:
            raise HarnessError(f"liveness did not report ok: {health}")
        request = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/v1/auth/bootstrap",
            data=json.dumps({"code": challenge}).encode("utf-8"),
            headers={"content-type": "application/json"}, method="POST")
        with urllib.request.urlopen(request, timeout=10) as response:
            if response.status not in {200, 201, 204}:
                raise HarnessError(f"bootstrap completion returned {response.status}")
        out(f"PASS PostgreSQL {server.version} readiness, liveness and bootstrap completion")
    finally:
        process.terminate()
        try:
            process.wait(timeout=15)
        except subprocess.TimeoutExpired:
            process.kill()

    step(f"PostgreSQL {server.version}: restart and repeat readiness")
    process = subprocess.Popen([str(binary), "serve"], env=environment, cwd=str(ROOT),
                               stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
    try:
        ready = wait_http(f"http://127.0.0.1:{port}/readyz")
        if '"status":"ready"' not in ready:
            raise HarnessError(f"restarted readiness did not report ready: {ready}")
        out(f"PASS PostgreSQL {server.version} repeated startup/readiness")
    finally:
        process.terminate()
        try:
            process.wait(timeout=15)
        except subprocess.TimeoutExpired:
            process.kill()

    step(f"PostgreSQL {server.version}: database dump and restore into a new database")
    original_root = system.ROOT
    try:
        system.ROOT = server.directory
        system.db_backup(values)
    finally:
        system.ROOT = original_root
    dumps = sorted((server.directory / "backups").glob("*.dump"))
    if not dumps:
        raise HarnessError("db-backup produced no dump")
    out(f"PASS PostgreSQL {server.version} database-only dump ({dumps[0].stat().st_size} bytes)")
    if server.version == "18":
        incompatible = dict(values)
        # Reuse the PostgreSQL 17 reference this run already pulled and verified;
        # a bare tag may not exist locally even though the digest-pinned image does.
        incompatible["MELODEE_DB_CLIENT_IMAGE"] = incompatible_client_image
        try:
            system.db_backup(incompatible)
        except system.Failure as error:
            if "cannot dump server major" not in str(error):
                raise HarnessError(f"incompatible client failed with the wrong diagnostic: {error}") from error
            out("PASS incompatible PostgreSQL 17 client refused for a PostgreSQL 18 server")
        else:
            raise HarnessError("an incompatible PostgreSQL 17 client dumped an 18 server")
        extra = sorted((server.directory / "backups").glob("*.dump"))
        if len(extra) > len(dumps):
            raise HarnessError("incompatible client left a partial dump")

    server.psql("postgres", "CREATE ROLE restore_owner LOGIN PASSWORD "
               f"'restore-{server.password}';")
    server.psql("postgres", "CREATE DATABASE melodee_restore OWNER restore_owner;")
    server.psql("postgres", "GRANT CONNECT, TEMPORARY ON DATABASE melodee_restore TO melodee_app;")
    restore_admin = (f"postgres://restore_owner:restore-{server.password}@127.0.0.1:"
                     f"{server.port}/melodee_restore")
    restore_env = server.directory / "restore.env"
    restore_env.write_text(
        "MELODEE_DATABASE_MODE=external\n"
        f"MELODEE_DB_ADMIN_URL={restore_admin}\n"
        f"MELODEE_DB_APP_URL={server.app_url.replace('/melodee_ext', '/melodee_restore')}\n"
        f"MELODEE_DB_CLIENT_IMAGE={client_image}\n"
        f"MELODEE_DB_TLS_CA_PATH={server.directory / 'ca'}\n")
    restore_env.chmod(0o600)
    deployment = recovery.Deployment(
        compose_files=[ROOT / "compose.yaml"], env_file=restore_env, project="melodee-harness",
        library=server.host_library, tls=server.directory / "tls", client_image=client_image)
    deployment.pg_restore(dumps[0].read_bytes(), url=restore_admin)
    restore_values = dict(values)
    restore_values["MELODEE_DB_ADMIN_URL"] = restore_admin
    restore_values["MELODEE_DB_APP_URL"] = restore_env.read_text().split("MELODEE_DB_APP_URL=", 1)[1].splitlines()[0]
    system.grant_external_runtime_role(restore_values)
    rows = int(deployment.psql("SELECT count(*) FROM schema_migration", url=restore_admin))
    accounts = int(deployment.psql("SELECT count(*) FROM account", url=restore_admin))
    if rows == 0 or accounts == 0:
        raise HarnessError("restored database is missing schema or bootstrap account")
    restored_runtime = run_api(
        binary, ["db", "preflight", "--role", "runtime"],
        {"MELODEE_DATABASE_URL": restore_values["MELODEE_DB_APP_URL"]})
    if "migration_ledger: present" not in restored_runtime.stdout:
        raise HarnessError("restored database did not report a migration ledger")
    out(f"PASS PostgreSQL {server.version} restore: {rows} migrations, {accounts} account(s)")


    step(f"PostgreSQL {server.version}: temporary database unavailability")
    outage_port = free_port()
    outage_env = dict(environment)
    outage_env["MELODEE_HTTP_BIND"] = f"127.0.0.1:{outage_port}"
    outage_log = server.directory / "outage-api.log"
    with outage_log.open("w") as log:
        process = subprocess.Popen([str(binary), "serve"], env=outage_env, cwd=str(ROOT),
                                   stdout=subprocess.DEVNULL, stderr=log, text=True)
    try:
        try:
            wait_http(f"http://127.0.0.1:{outage_port}/readyz")
        except HarnessError as error:
            process.terminate()
            raise HarnessError(f"{error}; process={process.poll()}; "
                               f"log={outage_log.read_text()[-800:]}") from error
        docker("stop", server.name)
        deadline = time.time() + 90
        while time.time() < deadline:
            status = http_status(f"http://127.0.0.1:{outage_port}/readyz")
            if status == 503:
                break
            time.sleep(1)
        else:
            raise HarnessError(f"readiness did not report 503 while the external database was down "
                               f"(last={http_status(f'http://127.0.0.1:{outage_port}/readyz')}, "
                               f"process={process.poll()}, "
                               f"stderr={(process.stderr.read() if process.poll() is not None else '')} )")
        if process.poll() is not None:
            raise HarnessError("the API process exited while the external database was unavailable")
        out(f"PASS PostgreSQL {server.version} liveness stayed up and readiness reported 503 "
            "while the database was unavailable")
    finally:
        process.terminate()
        try:
            process.wait(timeout=15)
        except subprocess.TimeoutExpired:
            process.kill()

def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--api-binary", default=str(ROOT / "api/target/debug/melodee-api"))
    parser.add_argument("--versions", nargs="+", default=["17", "18"], choices=["17", "18"])
    parser.add_argument("--pg17-image", default="postgres:17.6-bookworm")
    parser.add_argument("--pg18-image", default="postgres:18.4-alpine")
    parser.add_argument("--run", default=f"external-{int(time.time())}")
    parser.add_argument("--keep", action="store_true")
    args = parser.parse_args(argv)
    binary = Path(args.api_binary).resolve()
    if not binary.is_file():
        print(f"ERROR: API binary not found: {binary}. Build it with "
              "`cargo build --locked --bin melodee-api` in api/.", file=sys.stderr)
        return 2
    images = {"17": args.pg17_image, "18": args.pg18_image}
    failures = []
    for version in args.versions:
        server = ExternalServer(version, images[version], f"melodee-ext-{args.run}-{version}")
        server.keep = args.keep
        try:
            server.start()
            exercise(server, binary, args.run, images[version], images["17"])
        except (HarnessError, system.Failure, recovery.RecoveryError, OSError, ValueError) as error:
            failures.append(f"PostgreSQL {version}: {error}")
            print(f"FAIL: PostgreSQL {version}: {error}", file=sys.stderr)
        finally:
            server.stop()
    out("")
    if failures:
        out(f"RESULT: FAIL ({len(failures)} version(s))")
        for failure in failures:
            out(f"  {failure}")
        return 1
    out(f"RESULT: PASS ({', '.join('PostgreSQL ' + v for v in args.versions)})")
    out("Disposable servers, databases and temporary directories were removed."
        if not args.keep else "Resources were kept for inspection.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
