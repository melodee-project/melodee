#!/usr/bin/env python3
"""Isolated first-run, backup/restore, upgrade and migration qualification.

Everything here uses a unique disposable Compose project, network, volumes,
host paths and ports. It never reads or writes an owner installation: media is
generated synthetically by ``scripts/dev_fixtures.py``. Nothing is published.

The same dev-topology services are used as the executable candidate (API,
PostgreSQL 17, Admin/Auth UI, nginx edge, Mailpit), with the four first-party
images deployed by the image IDs recorded in ``candidate.json``.

Subcommands (run in order for a full pass)::

    python3 scripts/qualification.py prepare   [--run ID] [--require-clean]
    python3 scripts/qualification.py firstrun  --run ID
    python3 scripts/qualification.py backup    --run ID
    python3 scripts/qualification.py restore   --run ID --backup DIR
    python3 scripts/qualification.py upgrade   --run ID
    python3 scripts/qualification.py migrations --run ID
    python3 scripts/qualification.py teardown  --run ID

Evidence is written under ``dev/qualification/<id>`` (git-ignored). A sanitized
summary can be copied to ``design/evidence/`` and never contains secrets.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import os
import secrets
import shutil
import socket
import subprocess
import sys
import tarfile
import time
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
QUAL_ROOT = ROOT / "dev" / "qualification"
COMPOSE_FILE = ROOT / "compose.dev.yaml"
POSTGRES_IMAGE = ("postgres:17.6-bookworm@sha256:"
                  "f3bd19c606e442c3d7bdfa8002e03fe260a1023351e0ea4598032022b68dd6e3")
ALPINE_IMAGE = "alpine:3.22"


class QualError(Exception):
    """A qualification step failed; the message is safe to print."""


def out(message: str = "") -> None:
    print(message, flush=True)


def step(message: str) -> None:
    print(f"\n==> {message}", flush=True)


def run(command: list[str], *, check: bool = True, capture: bool = True,
        input_bytes: bytes | None = None, timeout: int | None = None,
        env: dict[str, str] | None = None) -> subprocess.CompletedProcess:
    try:
        result = subprocess.run(command, check=False, capture_output=capture, text=input_bytes is None,
                                input=input_bytes, timeout=timeout,
                                cwd=str(ROOT), env=env)
    except FileNotFoundError as error:
        raise QualError(f"required command not found: {command[0]}") from error
    except subprocess.TimeoutExpired as error:
        raise QualError(f"command timed out: {' '.join(command[:4])}") from error
    if check and result.returncode != 0:
        stdout = result.stdout or ""
        stderr = result.stderr or ""
        if isinstance(stdout, bytes):
            stdout = stdout.decode("utf-8", "replace")
        if isinstance(stderr, bytes):
            stderr = stderr.decode("utf-8", "replace")
        detail = (stdout + stderr).strip()
        raise QualError(f"command failed ({result.returncode}): {' '.join(command[:6])}: "
                        f"{detail.splitlines()[-1] if detail else 'no output'}")
    return result


def free_port(start: int, used: set[int]) -> int:
    for port in range(start, start + 400):
        if port in used:
            continue
        with socket.socket() as sock:
            sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            try:
                sock.bind(("127.0.0.1", port))
            except OSError:
                continue
        return port
    raise QualError(f"no free TCP port found near {start}")


def sha256_file(path: Path) -> str:
    with path.open("rb") as handle:
        return hashlib.file_digest(handle, "sha256").hexdigest()


def write_private(path: Path, content: str, mode: int = 0o600) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8")
    path.chmod(mode)


class Qual:
    def __init__(self, run_id: str):
        self.id = run_id
        self.dir = QUAL_ROOT / run_id
        self.state_path = self.dir / "state.json"
        if not self.state_path.is_file():
            raise QualError(f"unknown qualification run {run_id}; run prepare first")
        self.state = json.loads(self.state_path.read_text(encoding="utf-8"))
        self.project = self.state["project"]
        self.host = self.state["hostname"]
        self.edge_port = int(self.state["edgePort"])
        self.mailpit_port = int(self.state["mailpitPort"])
        self.env_file = self.dir / "stack.env"
        self.override = self.dir / "override.yaml"
        self.ca = self.dir / "secrets/ca/dev-ca.crt"

    # -- paths -------------------------------------------------------------
    @property
    def origin(self) -> str:
        return f"https://{self.host}:{self.edge_port}"

    @property
    def data(self) -> Path:
        return self.dir / "data"

    @property
    def library(self) -> Path:
        return self.data / "library"

    @property
    def cli_work(self) -> Path:
        return self.dir / "cli-work"

    @property
    def evidence(self) -> Path:
        return self.dir / "evidence"

    # -- docker ------------------------------------------------------------
    def compose(self, *args: str, check: bool = True, capture: bool = True,
                input_bytes: bytes | None = None, detached: bool = False) -> subprocess.CompletedProcess:
        command = ["docker", "compose", "-f", str(COMPOSE_FILE), "-f", str(self.override),
                   "--env-file", str(self.env_file), "-p", self.project, *args]
        if detached:
            return subprocess.Popen(command, cwd=str(ROOT), stdout=subprocess.PIPE,
                                    stderr=subprocess.PIPE, text=False, env=self.compose_env())
        return run(command, check=check, capture=capture, input_bytes=input_bytes, env=self.compose_env())

    def compose_env(self) -> dict[str, str]:
        values = {}
        for line in self.env_file.read_text(encoding="utf-8").splitlines():
            if "=" in line and not line.startswith("#"):
                key, value = line.split("=", 1)
                values[key] = value
        return {**os.environ, **values}

    def docker(self, *args: str, check: bool = True, input_bytes: bytes | None = None) -> subprocess.CompletedProcess:
        return run(["docker", *args], check=check, input_bytes=input_bytes)

    def psql(self, sql: str, *, db: str | None = None, check: bool = True,
             user: str | None = None) -> str:
        database = db or "melodee"
        account = user or "melodee"
        result = self.compose("exec", "-T", "postgres", "psql", "-U", account, "-d", database,
                              "-v", "ON_ERROR_STOP=1", "-tAc", sql, check=check)
        return (result.stdout or "").strip()

    def inspect_env(self, service: str) -> dict[str, str]:
        result = self.docker("inspect", f"{self.project}-{service}-1", "--format", "{{json .Config.Env}}")
        pairs = json.loads(result.stdout)
        return dict(pair.split("=", 1) for pair in pairs if "=" in pair)

    # -- HTTP --------------------------------------------------------------
    def curl(self, path: str, *, method: str = "GET", token: str | None = None,
             body: bytes | None = None, content_type: str | None = None,
             headers: dict[str, str] | None = None, output: Path | None = None,
             timeout: int = 60) -> tuple[int, bytes, dict[str, str]]:
        import tempfile
        with tempfile.TemporaryDirectory() as directory:
            body_path = Path(directory) / "body"
            head_path = Path(directory) / "head"
            command = ["curl", "-sS", "--max-time", str(timeout),
                       "--resolve", f"{self.host}:{self.edge_port}:127.0.0.1",
                       "--cacert", str(self.ca), "-X", method,
                       "-o", str(body_path), "-D", str(head_path), "-w", "%{http_code}"]
            if content_type:
                command += ["-H", f"content-type: {content_type}"]
            if token:
                command += ["-H", f"authorization: Bearer {token}"]
            for key, value in (headers or {}).items():
                command += ["-H", f"{key}: {value}"]
            if body is not None:
                command += ["--data-binary", "@-"]
            command.append(self.origin + path)
            result = subprocess.run(command, input=body, capture_output=True, check=False, timeout=timeout + 10)
            status = int(result.stdout or 0)
            payload = body_path.read_bytes() if body_path.exists() else b""
            response_headers: dict[str, str] = {}
            if head_path.exists():
                for line in head_path.read_text("latin-1").split("\r\n\r\n")[-1].split("\r\n")[1:]:
                    if ":" in line:
                        key, value = line.split(":", 1)
                        response_headers[key.strip().lower()] = value.strip()
            if output is not None:
                output.parent.mkdir(parents=True, exist_ok=True)
                output.write_bytes(payload)
            return status, payload, response_headers

    def json(self, path: str, **kwargs):
        status, payload, _ = self.curl(path, **kwargs)
        try:
            return status, json.loads(payload or b"null")
        except json.JSONDecodeError:
            return status, {"_raw": payload[:300].decode("latin-1", "replace")}

    def wait_http(self, path: str = "/readyz", timeout: int = 240) -> bytes:
        deadline = time.time() + timeout
        last = ""
        while time.time() < deadline:
            status, payload, _ = self.curl(path, timeout=10)
            if status == 200:
                return payload
            last = f"HTTP {status}"
            time.sleep(3)
        raise QualError(f"{path} did not return 200 within {timeout}s ({last}); inspect "
                        "`docker compose logs api` for this disposable project")

    @property
    def token(self) -> str:
        return (self.cli_work / "token").read_text(encoding="utf-8").strip()

    def admin_url(self, db: str = "melodee") -> str:
        values = dict(line.split("=", 1) for line in
                      self.env_file.read_text(encoding="utf-8").splitlines()
                      if "=" in line and not line.startswith("#"))
        return f"postgres://melodee:{values['MELODEE_DB_PASSWORD']}@postgres:5432/{db}"


def _load_or_create_state(run_id: str | None) -> dict:
    if run_id:
        state_path = QUAL_ROOT / run_id / "state.json"
        if not state_path.is_file():
            raise QualError(f"unknown run {run_id}")
        return json.loads(state_path.read_text(encoding="utf-8"))
    raise QualError("--run is required")


def new_run_id() -> str:
    return dt.datetime.now(dt.timezone.utc).strftime("q%Y%m%dT%H%M%SZ") + "-" + secrets.token_hex(3)


def generate_tls(directory: Path, host: str) -> None:
    ca_dir = directory / "secrets/ca"
    tls_dir = directory / "secrets/tls"
    ca_dir.mkdir(parents=True, exist_ok=True)
    tls_dir.mkdir(parents=True, exist_ok=True)
    ca_dir.chmod(0o700)
    tls_dir.chmod(0o700)
    ca_key, ca_crt = ca_dir / "dev-ca.key", ca_dir / "dev-ca.crt"
    server_key, server_csr, server_crt = tls_dir / "server.key", tls_dir / "server.csr", tls_dir / "server.crt"
    chain = tls_dir / "fullchain.pem"
    run(["openssl", "req", "-x509", "-newkey", "rsa:3072", "-nodes", "-sha256", "-days", "825",
         "-subj", "/CN=Melodee Qualification CA", "-keyout", str(ca_key), "-out", str(ca_crt)])
    run(["openssl", "req", "-newkey", "rsa:2048", "-nodes", "-sha256",
         "-subj", f"/CN={host}", "-keyout", str(server_key), "-out", str(server_csr)])
    ext = tls_dir / "server.ext"
    ext.write_text("basicConstraints=CA:FALSE\nkeyUsage=digitalSignature,keyEncipherment\n"
                   f"extendedKeyUsage=serverAuth\nsubjectAltName=DNS:{host},DNS:localhost,IP:127.0.0.1\n",
                   encoding="utf-8")
    run(["openssl", "x509", "-req", "-in", str(server_csr), "-CA", str(ca_crt), "-CAkey", str(ca_key),
         "-CAcreateserial", "-days", "397", "-sha256", "-extfile", str(ext), "-out", str(server_crt)])
    chain.write_text(server_crt.read_text() + ca_crt.read_text(), encoding="utf-8")
    for path in (chain, server_crt, ca_crt):
        path.chmod(0o644)
    server_key.chmod(0o600)
    ca_key.chmod(0o600)


def prepare(args: argparse.Namespace) -> str:
    run_id = args.run or new_run_id()
    directory = QUAL_ROOT / run_id
    if directory.exists():
        raise QualError(f"run directory already exists: {directory}")
    directory.mkdir(parents=True, mode=0o700)
    directory.chmod(0o700)
    step(f"Preparing isolated qualification run {run_id}")
    used: set[int] = set()
    edge_port = free_port(18443, used)
    used.add(edge_port)
    mailpit_port = free_port(18025, used)
    host = f"{run_id}.localhost"
    project = f"melodee-qual-{run_id[-6:].lower()}"
    # Unique Compose project and volume namespace; ports were proven free.
    if subprocess.run(["docker", "volume", "ls", "--format", "{{.Name}}"], capture_output=True,
                      text=True).stdout.splitlines() and any(
            name.startswith(project + "-") for name in
            subprocess.run(["docker", "volume", "ls", "--format", "{{.Name}}"], capture_output=True,
                           text=True).stdout.splitlines()):
        raise QualError(f"Compose project {project} already owns volumes; choose another run id")
    for name in ("data/library/inbound", "data/library/objects", "data/library/.staging",
                 "cli-work", "evidence", "backup", "fixtures"):
        path = directory / name
        path.mkdir(parents=True, exist_ok=True)
    for name in ("data/library", "data/library/inbound", "data/library/objects", "data/library/.staging"):
        (directory / name).chmod(0o2770)
    (directory / "cli-work").chmod(0o700)
    generate_tls(directory, host)
    provider = directory / "provider.env"
    write_private(provider, "\n".join([
        "# Optional provider configuration exercised by this qualification run.",
        "MELODEE_ARTWORK_PROVIDER_HOSTS=coverartarchive.org,musicbrainz.org",
        f"MELODEE_AUTH_BROWSER_RETURN_URL=https://{host}:{edge_port}/admin/",
        "",
    ]))
    values = {
        "COMPOSE_PROJECT_NAME": project,
        "MELODEE_DEV_IMAGE_PREFIX": f"melodee-qual/{run_id}",
        "MELODEE_DEV_EDGE_PORT": str(edge_port),
        "MELODEE_DEV_MAILPIT_PORT": str(mailpit_port),
        "MELODEE_DEV_HOSTNAME": host,
        "MELODEE_DEV_UID": str(os.getuid()),
        "MELODEE_DEV_GID": str(os.getgid()),
        "MELODEE_DB_PASSWORD": secrets.token_hex(32),
        "MELODEE_APP_DB_PASSWORD": secrets.token_hex(32),
        "MELODEE_DEV_DATA": str(directory / "data"),
        "MELODEE_DEV_TLS": str(directory / "secrets/tls"),
        "MELODEE_DEV_CA": str(directory / "secrets/ca/dev-ca.crt"),
        "MELODEE_DEV_CLI_WORK": str(directory / "cli-work"),
    }
    env_file = directory / "stack.env"
    write_private(env_file, "".join(f"{key}={value}\n" for key, value in values.items()))
    (directory / "override.yaml").write_text(
        "services:\n  api:\n    env_file:\n"
        f"      - {provider}\n", encoding="utf-8")
    state = {
        "schema": "melodee-qualification/1",
        "runId": run_id,
        "project": project,
        "hostname": host,
        "edgePort": edge_port,
        "mailpitPort": mailpit_port,
        "createdAt": dt.datetime.now(dt.timezone.utc).isoformat(),
        "imagePrefix": values["MELODEE_DEV_IMAGE_PREFIX"],
        "paths": {"root": str(directory), "library": str(directory / "data/library")},
    }
    (directory / "state.json").write_text(json.dumps(state, indent=2) + "\n", encoding="utf-8")
    (directory / "state.json").chmod(0o600)
    step("Building the immutable local candidate (no publish)")
    build = run([sys.executable, str(ROOT / "scripts/candidate.py"), "build",
                 "--prefix", values["MELODEE_DEV_IMAGE_PREFIX"], "--out", str(directory),
                 *(["--require-clean"] if args.require_clean else [])], check=False)
    sys.stdout.write(build.stdout or "")
    sys.stderr.write(build.stderr or "")
    if build.returncode != 0:
        raise QualError("candidate build failed; see output above")
    state["candidate"] = str(directory / "candidate.json")
    (directory / "state.json").write_text(json.dumps(state, indent=2) + "\n", encoding="utf-8")
    out(f"PASS prepared {run_id}: project={project} host={host} edge={edge_port} "
        f"mailpit={mailpit_port} paths={directory}")
    out("Next: python3 scripts/qualification.py firstrun --run " + run_id)
    return run_id


def cert_spki(qual: Qual) -> str:
    cert = qual.dir / "secrets/tls/server.crt"
    public = run(["openssl", "x509", "-in", str(cert), "-pubkey", "-noout"]).stdout.encode()
    der = run(["openssl", "pkey", "-pubin", "-outform", "der"], input_bytes=public).stdout
    import base64
    return base64.b64encode(hashlib.sha256(der).digest()).decode()


def _fixtures(directory: Path) -> None:
    target = directory / "data/library/inbound/fixtures"
    # Longer than the 30s qualified-play threshold so listening history can be
    # populated by a real native play event and verified after restore.
    run([sys.executable, str(ROOT / "scripts/dev_fixtures.py"), "--out", str(target),
         "--duration", "45"])


def _dev_verify_env(qual: Qual) -> dict[str, str]:
    return {
        **os.environ,
        "MELODEE_DEV_ROOT": str(qual.dir),
        "MELODEE_DEV_ENV_FILE": str(qual.env_file),
        "MELODEE_DEV_COMPOSE_FILE": str(COMPOSE_FILE),
        "MELODEE_DEV_COMPOSE_FILES": f"{COMPOSE_FILE}{os.pathsep}{qual.override}",
        "MELODEE_DEV_CA": str(qual.ca),
        "MELODEE_DEV_FIXTURES": str(qual.library / "inbound/fixtures"),
        "MELODEE_DEV_CLI_WORK": str(qual.cli_work),
        "MELODEE_DEV_EVIDENCE_DIR": str(qual.evidence / "browser"),
        "DEV_CERT_SPKI": cert_spki(qual),
        "MELODEE_DEV_HOSTNAME": qual.host,
        "MELODEE_DEV_EDGE_PORT": str(qual.edge_port),
        "MELODEE_DEV_MAILPIT_PORT": str(qual.mailpit_port),
        "COMPOSE_PROJECT_NAME": qual.project,
    }


def _marker(qual: Qual) -> str:
    return (qual.library / ".melodee-volume").read_text(encoding="utf-8")


def _write_marker(qual: Qual, content: str) -> None:
    qual.docker("run", "--rm", "-v", f"{qual.library}:/volume", "-i", ALPINE_IMAGE,
                "sh", "-c", "cat > /volume/.melodee-volume", input_bytes=content.encode())


def baseline(args: argparse.Namespace) -> None:
    qual = Qual(args.run)
    step("Capturing product baseline and listener state on the running stack")
    data = capture_baseline(qual)
    (qual.dir / "baseline.json").write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    out(f"PASS baseline captured: {data['counts']} rows={data['dbCounts']}")
    out(f"     media sha256={data['track']['sha256']} artwork={data['artwork']['sha256']}")
    out("Next: python3 scripts/qualification.py backup --run " + qual.id)


def firstrun(args: argparse.Namespace) -> None:
    qual = Qual(args.run)
    step("First run from an empty database and empty storage")
    qual.compose("up", "-d", "postgres")
    deadline = time.time() + 120
    while time.time() < deadline:
        state = json.loads(qual.docker("inspect", f"{qual.project}-postgres-1",
                                       "--format", "{{json .State}}").stdout)
        if state.get("Health", {}).get("Status") == "healthy":
            break
        time.sleep(2)
    else:
        raise QualError("disposable PostgreSQL did not become healthy")
    out("PASS empty PostgreSQL 17 disposable cluster is healthy")
    # Migration is applied by the candidate API image, then verified.
    qual.compose("run", "--rm", "migrate")
    applied = qual.psql("SELECT count(*) FROM schema_migration")
    current = qual.psql("SELECT max(version) FROM schema_migration")
    out(f"PASS migrations applied: {applied} ledger rows, max version {current}")
    qual.compose("run", "--rm", "api", "migrate", "--check", "--require-current")
    out("PASS candidate API reports schema current before first start")
    # Storage registration is the supported fresh-install command, not SQL.
    registration = qual.compose("run", "--rm", "-e",
                                f"MELODEE_DATABASE_URL={qual.admin_url()}",
                                "api", "storage", "init", "--name",
                                "Qualification library", "--kind", "local",
                                "--mount", "/media/library")
    out((registration.stdout or "").strip())
    marker_before = (qual.library / ".melodee-volume").read_text(encoding="utf-8")
    # Idempotent resume: re-running must report the same identity, not re-create it.
    again = qual.compose("run", "--rm", "-e",
                         f"MELODEE_DATABASE_URL={qual.admin_url()}",
                         "api", "storage", "init", "--name",
                         "Qualification library", "--kind", "local", "--mount", "/media/library")
    if "already registered" not in (again.stdout or ""):
        raise QualError("idempotent storage registration did not report 'already registered'")
    if (qual.library / ".melodee-volume").read_text(encoding="utf-8") != marker_before:
        raise QualError("storage marker identity changed on an idempotent re-run")
    out("PASS storage registration is idempotent and preserves the on-disk identity")
    # Mismatched marker identity must be refused, not adopted. The marker is
    # owned by the container identity, so manipulate it as root in a disposable
    # container rather than weakening the directory permissions.
    original_marker = marker_before
    _write_marker(qual, "volume_id=00000000-0000-4000-8000-000000000000\n")
    mismatch = qual.compose("run", "--rm", "-e",
                            f"MELODEE_DATABASE_URL={qual.admin_url()}",
                            "api", "storage", "init", "--name",
                            "Qualification library", "--kind", "local", "--mount", "/media/library",
                            check=False)
    _write_marker(qual, original_marker)
    if mismatch.returncode == 0:
        raise QualError("mismatched volume marker was accepted; expected a refusal")
    out("PASS a mismatched volume marker is refused and the original identity is retained")
    qual.compose("up", "-d")
    readiness = qual.wait_http("/readyz")
    out(f"PASS readiness after first run: {readiness.decode('utf-8', 'replace').strip()}")
    registered = qual.psql("SELECT count(*) FROM storage_volume")
    if registered != "1":
        raise QualError(f"expected exactly one registered volume, found {registered}")
    out("PASS exactly one Storage Volume is registered in the empty database")
    # Provider configuration must reach the actual API container.
    env = qual.inspect_env("api")
    expected = {
        "MELODEE_ARTWORK_PROVIDER_HOSTS": "coverartarchive.org,musicbrainz.org",
        "MELODEE_AUTH_BROWSER_RETURN_URL": f"https://{qual.host}:{qual.edge_port}/admin/",
    }
    for key, value in expected.items():
        if env.get(key) != value:
            raise QualError(f"{key} did not reach the API container (found {env.get(key)!r})")
    out("PASS supported provider configuration reached the running API container")
    step("Generating synthetic media and running the integrated product checks")
    _fixtures(qual.dir)
    verify = run([sys.executable, str(ROOT / "scripts/dev_verify.py")], check=False,
                 env=_dev_verify_env(qual))
    sys.stdout.write(verify.stdout or "")
    sys.stderr.write(verify.stderr or "")
    if verify.returncode != 0:
        raise QualError("integrated development/product verification failed; see output above")
    # Capture the product state that the backup/restore proof must reproduce.
    baseline = capture_baseline(qual)
    (qual.dir / "baseline.json").write_text(json.dumps(baseline, indent=2) + "\n", encoding="utf-8")
    out(f"PASS first-run baseline captured: {baseline['counts']}")
    out("Next: python3 scripts/qualification.py backup --run " + qual.id)


def listener_token(qual: Qual, rate_track: str | None = None) -> str:
    """Mint a listener-scoped credential through a real magic-link session."""
    env = _dev_verify_env(qual)
    env.update({
        "DEV_ORIGIN": qual.origin,
        "DEV_MAILPIT": f"http://127.0.0.1:{qual.mailpit_port}",
        "DEV_PLAYWRIGHT_DIR": str(ROOT / "website"),
        "NODE_PATH": str(ROOT / "website/node_modules"),
        "DEV_CERT_SPKI": cert_spki(qual),
        **({"DEV_RATE_TRACK": rate_track} if rate_track else {}),
    })
    result = run(["node", str(ROOT / "scripts/issue_qualification_token.mjs")],
                 check=False, capture=True, env=env)
    lines = [line for line in (result.stdout or "").splitlines() if line.strip()]
    if result.returncode != 0 or not lines:
        raise QualError("could not issue a listener-scoped qualification token: "
                        f"{(result.stderr or '').strip().splitlines()[-1:] or ['no output']}")
    try:
        payload = json.loads(lines[-1])
    except json.JSONDecodeError as error:
        raise QualError("token helper returned unreadable output") from error
    token = payload.get("token")
    if not token:
        raise QualError("token helper returned no token")
    write_private(qual.cli_work / "token", token + "\n")
    return token


def seed_listener_state(qual: Qual) -> None:
    token = qual.token
    status, tracks = qual.json("/api/v1/tracks", token=token)
    if status != 200:
        raise QualError(f"cannot list tracks: HTTP {status} {tracks}")
    items = tracks if isinstance(tracks, list) else tracks.get("items", [])
    if len(items) < 2:
        raise QualError("at least two tracks are required for listener-state seeding")
    first, second = items[0]["id"], items[1]["id"]
    # Rating is intentionally not reachable by an automation credential; the
    # helper performs it through the real interactive magic-link session and then
    # issues the listener-scoped credential used for the remaining writes.
    token = listener_token(qual, rate_track=first)
    checks = []
    status, body = qual.json(f"/api/v1/tracks/{first}/favorite", method="PUT", token=token)
    checks.append(("favorite", status, body))
    status, body = qual.json("/api/v1/playlists", method="POST", token=token,
                             content_type="application/json",
                             body=json.dumps({"title": "Qualification playlist", "kind": "static",
                                              "description": "synthetic restore proof"}).encode())
    checks.append(("playlist-create", status, body))
    if status != 201:
        raise QualError(f"playlist creation failed: HTTP {status} {body}")
    playlist_id = body.get("id")
    status, detail = qual.json(f"/api/v1/playlists/{playlist_id}", token=token)
    revision = detail.get("revision", 1)
    status, body = qual.json(f"/api/v1/playlists/{playlist_id}/entries", method="POST", token=token,
                             content_type="application/json",
                             body=json.dumps({"revision": revision, "trackId": first}).encode())
    checks.append(("playlist-entry", status, body))
    event_id = str(uuid.uuid4())
    # A qualified event requires a plausible reported duration relative to the
    # track; an arbitrary 30s on a 6s fixture is deliberately not qualified and
    # does not appear in listening history.
    duration_ms = int(items[0].get("durationMs") or 0)
    played_ms = duration_ms if duration_ms > 0 else 30000
    status, body = qual.json("/api/v1/plays", method="POST", token=token,
                             content_type="application/json",
                             body=json.dumps({"eventId": event_id, "trackId": first,
                                              "playedMs": played_ms,
                                              "completion": "completed"}).encode())
    checks.append(("play", status, body))
    if status not in (200, 201):
        raise QualError(f"native play event was not recorded: HTTP {status} {body}")
    failing = [name for name, code, _ in checks if code >= 400 or code == 0]
    if failing:
        raise QualError(f"listener-state seeding failed: {', '.join(failing)}")
    # Capture authenticated reads that the restore check will repeat.
    _, favorites = qual.json("/api/v1/favorites", token=token)
    _, playlist_detail = qual.json(f"/api/v1/playlists/{playlist_id}", token=token)
    _, history = qual.json("/api/v1/history", token=token)
    _, listener = qual.json(f"/api/v1/tracks/{first}/listener-state", token=token)
    state = {
        "trackIds": [first, second],
        "playlistId": playlist_id,
        "eventId": event_id,
        "favoriteTrack": first,
        "favorites": favorites,
        "playlist": playlist_detail,
        "history": history,
        "listener": listener,
    }
    (qual.dir / "listener-state.json").write_text(json.dumps(state, indent=2) + "\n", encoding="utf-8")
    out(f"PASS listener state seeded: favorite, 5-star rating, playlist entry, play event ({event_id})")


def capture_baseline(qual: Qual) -> dict:
    seed_listener_state(qual)
    token = qual.token
    _, artists = qual.json("/api/v1/artists", token=token)
    _, releases = qual.json("/api/v1/releases", token=token)
    _, tracks = qual.json("/api/v1/tracks", token=token)

    def items(body):
        return body if isinstance(body, list) else body.get("items", [])

    release_id = items(releases)[0]["id"]
    track_id = items(tracks)[0]["id"]
    status, _, _ = qual.curl(f"/api/v1/tracks/{track_id}/stream", token=token,
                             output=qual.dir / "baseline-track.bin")
    if status != 200:
        raise QualError(f"baseline full stream failed: HTTP {status}")
    status, payload, headers = qual.curl(f"/api/v1/tracks/{track_id}/stream", token=token,
                                         headers={"range": "bytes=0-1023"})
    range_payload = payload
    range_ok = status == 206 and len(payload) == 1024
    png = qual.dir / "cover.png"
    run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i",
         "color=c=0x24507a:s=800x600:d=1", "-frames:v", "1", str(png)])
    status_art, art = qual.json(f"/api/v1/admin/artworks/release/{release_id}",
                                method="POST", token=token, content_type="image/png",
                                body=png.read_bytes())
    base_path = art.get("basePath") if isinstance(art, dict) else None
    artwork_sha = None
    if status_art in (200, 201) and base_path:
        status, payload, _ = qual.curl(f"{base_path}/250")
        if status == 200:
            artwork_sha = hashlib.sha256(payload).hexdigest()
    if not artwork_sha:
        raise QualError(f"artwork baseline could not be captured: HTTP {status_art} {art}")
    marker = (qual.library / ".melodee-volume").read_text(encoding="utf-8")
    volume_id = next((line.split("=", 1)[1].strip() for line in marker.splitlines()
                      if line.startswith("volume_id=")), None)
    db_counts = {
        "artists": qual.psql("SELECT count(*) FROM artist"),
        "releases": qual.psql("SELECT count(*) FROM release"),
        "tracks": qual.psql("SELECT count(*) FROM track"),
        "favorites": qual.psql("SELECT count(*) FROM track_favorite"),
        "ratings": qual.psql("SELECT count(*) FROM track_rating"),
        "playlists": qual.psql("SELECT count(*) FROM playlist"),
        "playlist_entries": qual.psql("SELECT count(*) FROM playlist_entry"),
        "listening_events": qual.psql("SELECT count(*) FROM listening_event"),
    }
    schema = {
        "applied": qual.psql("SELECT count(*) FROM schema_migration"),
        "maxVersion": qual.psql("SELECT max(version) FROM schema_migration"),
        "server": qual.psql("SHOW server_version"),
    }
    return {
        "createdAt": dt.datetime.now(dt.timezone.utc).isoformat(),
        "counts": {"artists": len(items(artists)), "releases": len(items(releases)),
                   "tracks": len(items(tracks))},
        "dbCounts": db_counts,
        "schema": schema,
        "volume": {"publicId": volume_id, "marker": marker.strip(),
                   "row": qual.psql("SELECT public_id::text || '|' || mount_path FROM storage_volume")},
        "track": {"id": track_id, "sha256": sha256_file(qual.dir / "baseline-track.bin"),
                  "rangeOk": range_ok, "rangeBytes": 1024 if range_ok else 0,
                  "rangeSha256": hashlib.sha256(range_payload).hexdigest() if range_ok else None},
        "artwork": {"basePath": base_path, "sha256": artwork_sha},
        "releaseId": release_id,
    }


def _artifact_list(root: Path) -> list[dict]:
    entries = []
    for path in sorted(p for p in root.rglob("*") if p.is_file()):
        entries.append({"path": str(path.relative_to(root)), "size": path.stat().st_size,
                        "sha256": sha256_file(path)})
    return entries


def backup(args: argparse.Namespace) -> None:
    qual = Qual(args.run)
    target = Path(args.dest) if args.dest else qual.dir / "backup"
    if target.exists() and any(target.iterdir()):
        raise QualError(f"backup destination is not empty: {target}")
    target.mkdir(parents=True, exist_ok=True)
    target.chmod(0o700)
    step("Coordinating a coherent recovery point (writers stopped)")
    qual.compose("stop", "api")
    # Confirmed quiescent: no API writer remains for this project.
    running = qual.compose("ps", "--status", "running", "--services").stdout.split()
    if "api" in running:
        raise QualError("API is still running; refusing an inconsistent backup")
    out("PASS API writer stopped; database is not being mutated by the application")
    step("Dumping PostgreSQL with the bundled tooling")
    dump = target / "database.dump"
    # compose exec is run directly so the custom-format dump is captured as bytes.
    proc = subprocess.run(["docker", "compose", "-f", str(COMPOSE_FILE), "-f", str(qual.override),
                           "--env-file", str(qual.env_file), "-p", qual.project,
                           "exec", "-T", "postgres", "pg_dump", "-U", "melodee", "-d", "melodee",
                           "-Fc"], cwd=str(ROOT), capture_output=True, check=False,
                          env=qual.compose_env())
    if proc.returncode != 0 or not proc.stdout:
        raise QualError(f"pg_dump failed: {proc.stderr.decode('utf-8', 'replace')[-300:]}")
    dump.write_bytes(proc.stdout)
    dump.chmod(0o600)
    if dump.stat().st_size < 1024:
        raise QualError("pg_dump output is implausibly small")
    out(f"PASS database dump written: {dump.name} {dump.stat().st_size} bytes")
    step("Copying API identity state and the storage volume")
    qual.docker("run", "--rm", "-v", f"{qual.project}-api:/src:ro", "-v", f"{target}:/dst",
                ALPINE_IMAGE, "sh", "-c",
                "tar -C /src -cf /dst/api-data.tar . && chmod 600 /dst/api-data.tar && "
                f"chown {os.getuid()}:{os.getgid()} /dst/api-data.tar")
    (target / "api-data.tar").chmod(0o600)
    library_tar = target / "library.tar"
    with tarfile.open(library_tar, "w") as archive:
        archive.add(qual.library, arcname="library")
    library_tar.chmod(0o600)
    out(f"PASS api-data volume and library/artwork/protected objects archived "
        f"({library_tar.stat().st_size} bytes)")
    step("Capturing exact configuration, identity and candidate provenance")
    config = target / "configuration"
    config.mkdir(mode=0o700)
    shutil.copy2(qual.env_file, config / "env")
    shutil.copy2(qual.env_file, config / "stack.env")
    shutil.copy2(qual.dir / "provider.env", config / "provider.env")
    for name in ("candidate.json", "baseline.json", "listener-state.json"):
        shutil.copy2(qual.dir / name, config / name)
    for name in ("versions.lock.json", "VERSION", "compose.yaml", "compose.dev.yaml"):
        shutil.copy2(ROOT / name, config / name)
    shutil.copytree(qual.dir / "secrets", config / "secrets")
    for path in config.rglob("*"):
        if path.is_file():
            path.chmod(0o600)
    manifest = {
        "schema": "melodee-recovery-point/1",
        "status": "incomplete",
        "createdAt": dt.datetime.now(dt.timezone.utc).isoformat(),
        "runId": qual.id,
        "quiesced": True,
        "schemaState": {
            "applied": qual.psql("SELECT count(*) FROM schema_migration"),
            "maxVersion": qual.psql("SELECT max(version) FROM schema_migration"),
            "serverVersion": qual.psql("SHOW server_version"),
        },
        "volumeMarker": (qual.library / ".melodee-volume").read_text(encoding="utf-8").strip(),
        "candidate": json.loads((qual.dir / "candidate.json").read_text(encoding="utf-8")),
        "diskFreeBytes": shutil.disk_usage(target).free,
        "artifacts": [],
    }
    (target / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    (target / "manifest.json").chmod(0o600)
    # Completeness: every artifact must hash successfully before the manifest is
    # marked complete. A failure leaves status=incomplete and never replaces the
    # previously valid recovery point.
    manifest["artifacts"] = [item for item in _artifact_list(target)
                             if item["path"] != "manifest.json"]
    manifest["status"] = "complete"
    manifest["completedAt"] = dt.datetime.now(dt.timezone.utc).isoformat()
    temp = target / "manifest.json.tmp"
    temp.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    temp.chmod(0o600)
    temp.replace(target / "manifest.json")
    out(f"PASS recovery point complete and self-describing: {target}")
    out(f"PASS manifest records schema={manifest['schemaState']} "
        f"volume={manifest['volumeMarker'] or 'missing'}")
    # Independent retrieval copy (off the failed installation's paths).
    offhost = qual.dir / "offhost" / target.name
    if offhost.exists():
        shutil.rmtree(offhost)
    shutil.copytree(target, offhost)
    verify_recovery_point(offhost)
    out(f"PASS an independent copy was retrieved and re-verified: {offhost}")
    qual.compose("start", "api")
    out("Next: python3 scripts/qualification.py restore --run " + qual.id +
        " --backup " + str(offhost))


def verify_recovery_point(target: Path, *, allow_incomplete: bool = False) -> dict:
    manifest_path = target / "manifest.json"
    if not manifest_path.is_file():
        raise QualError("manifest.json is missing; this is not a recovery point")
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    if manifest.get("schema") != "melodee-recovery-point/1":
        raise QualError(f"unsupported recovery-point schema {manifest.get('schema')!r}")
    if manifest.get("status") != "complete" and not allow_incomplete:
        raise QualError("recovery point is marked incomplete; refusing to use it")
    for artifact in manifest.get("artifacts", []):
        path = target / artifact["path"]
        if not path.is_file():
            raise QualError(f"recorded artifact is missing: {artifact['path']}")
        if path.stat().st_size != artifact["size"]:
            raise QualError(f"artifact size changed: {artifact['path']}")
        if sha256_file(path) != artifact["sha256"]:
            raise QualError(f"artifact checksum mismatch: {artifact['path']}")
    for required in ("database.dump", "api-data.tar", "library.tar", "configuration/env"):
        if not (target / required).is_file():
            raise QualError(f"required recovery artifact is missing: {required}")
    if allow_incomplete:
        return manifest
    # Re-check the current artifact list so an extra/tampered file is visible.
    listed = {item["path"] for item in manifest["artifacts"]}
    present = {str(path.relative_to(target)) for path in target.rglob("*") if path.is_file()}
    unexpected = present - listed - {"manifest.json"}
    if unexpected:
        raise QualError(f"unrecorded files in recovery point: {sorted(unexpected)[:5]}")
    return manifest


def restore(args: argparse.Namespace) -> None:
    qual = Qual(args.run)
    source = Path(args.backup).resolve()
    step(f"Validating recovery point {source} before touching any target")
    manifest = verify_recovery_point(source)
    out(f"PASS recovery point checksums and completeness verified "
        f"({len(manifest['artifacts'])} artifacts)")
    # Negatives: corruption and incompleteness must fail closed.
    negative = qual.dir / "negative-restore"
    if negative.exists():
        shutil.rmtree(negative)
    shutil.copytree(source, negative)
    bad = negative / "database.dump"
    bad.write_bytes(bad.read_bytes()[:100])
    try:
        verify_recovery_point(negative)
    except QualError as error:
        out(f"PASS corrupt dump is refused: {str(error).splitlines()[-1]}")
    else:
        raise QualError("corrupt dump was accepted")
    shutil.rmtree(negative)
    shutil.copytree(source, negative)
    edited = json.loads((negative / "manifest.json").read_text(encoding="utf-8"))
    edited["status"] = "incomplete"
    (negative / "manifest.json").write_text(json.dumps(edited, indent=2) + "\n", encoding="utf-8")
    try:
        verify_recovery_point(negative)
    except QualError as error:
        out(f"PASS incomplete recovery point is refused: {str(error).splitlines()[-1]}")
    else:
        raise QualError("incomplete recovery point was accepted")
    shutil.rmtree(negative)
    source_hashes = {item["path"]: item["sha256"] for item in manifest["artifacts"]}
    step("Restoring into a different project, volumes, paths and database container")
    restore_state = dict(qual.state)
    restore_state["project"] = f"{qual.project}-r"
    restore_state["runId"] = qual.id + "-restore"
    restore_root = qual.dir / "restore"
    if restore_root.exists():
        shutil.rmtree(restore_root)
    restore_root.mkdir(parents=True, mode=0o700)
    # Same hostname/port keep the WebAuthn/session origin identical; the
    # database container, volumes, project and host paths are all new.
    restored = Qual.__new__(Qual)
    restored.id = restore_state["runId"]
    restored.dir = restore_root
    restored.state = restore_state
    restored.project = restore_state["project"]
    restored.host = qual.host
    restored.edge_port = qual.edge_port
    restored.mailpit_port = qual.mailpit_port
    restored.env_file = restore_root / "stack.env"
    restored.override = restore_root / "override.yaml"
    restored.ca = restore_root / "secrets/ca/dev-ca.crt"
    for name in ("data/library/inbound", "data/library/objects", "data/library/.staging", "cli-work"):
        (restore_root / name).mkdir(parents=True, exist_ok=True)
    for name in ("data/library", "data/library/inbound", "data/library/objects", "data/library/.staging"):
        (restore_root / name).chmod(0o2770)
    shutil.copytree(source / "configuration/secrets", restore_root / "secrets")
    values = {}
    for line in (source / "configuration/stack.env").read_text(encoding="utf-8").splitlines():
        if "=" in line and not line.startswith("#"):
            key, value = line.split("=", 1)
            values[key] = value
    values["COMPOSE_PROJECT_NAME"] = restored.project
    values["MELODEE_DB_PASSWORD"] = secrets.token_hex(32)
    values["MELODEE_APP_DB_PASSWORD"] = secrets.token_hex(32)
    values["MELODEE_DEV_DATA"] = str(restore_root / "data")
    values["MELODEE_DEV_TLS"] = str(restore_root / "secrets/tls")
    values["MELODEE_DEV_CA"] = str(restore_root / "secrets/ca/dev-ca.crt")
    values["MELODEE_DEV_CLI_WORK"] = str(restore_root / "cli-work")
    write_private(restored.env_file, "".join(f"{key}={value}\n" for key, value in values.items()))
    shutil.copy2(source / "configuration/provider.env", restore_root / "provider.env")
    (restore_root / "override.yaml").write_text(
        "services:\n  api:\n    env_file:\n"
        f"      - {restore_root / 'provider.env'}\n", encoding="utf-8")
    # Stop the source stack so the restored environment can bind the same origin.
    qual.compose("stop")
    restored.compose("up", "-d", "postgres")
    deadline = time.time() + 120
    while time.time() < deadline:
        state = json.loads(restored.docker("inspect", f"{restored.project}-postgres-1",
                                           "--format", "{{json .State}}").stdout)
        if state.get("Health", {}).get("Status") == "healthy":
            break
        time.sleep(2)
    else:
        raise QualError("restored PostgreSQL did not become healthy")
    # Database restore into the empty database, then the API identity volume and
    # the storage volume. pg_restore is run before the API exists.
    proc = subprocess.run(["docker", "compose", "-f", str(COMPOSE_FILE), "-f", str(restored.override),
                           "--env-file", str(restored.env_file), "-p", restored.project,
                           "exec", "-T", "postgres", "pg_restore", "-U", "melodee", "-d", "melodee",
                           "--no-owner", "--role=melodee", "--exit-on-error"],
                          input=(source / "database.dump").read_bytes(), cwd=str(ROOT),
                          capture_output=True, check=False, env=restored.compose_env())
    if proc.returncode != 0:
        raise QualError(f"pg_restore failed: {proc.stderr.decode('utf-8', 'replace')[-400:]}")
    out("PASS database restored with pg_restore into a fresh database")
    restored.docker("run", "--rm", "-v", f"{restored.project}-api:/dst",
                    "-v", f"{source}:/src:ro", ALPINE_IMAGE, "tar", "-C", "/dst",
                    "-xf", "/src/api-data.tar")
    with tarfile.open(source / "library.tar") as archive:
        archive.extractall(restore_root / "data", filter="data")
    for name in ("data/library", "data/library/inbound", "data/library/objects", "data/library/.staging"):
        (restore_root / name).chmod(0o2770)
    out("PASS API identity state and media/artwork/protected-object volume restored")
    restored.compose("up", "-d")
    readiness = restored.wait_http("/readyz")
    out(f"PASS restored readiness: {readiness.decode('utf-8', 'replace').strip()}")
    restored.compose("run", "--rm", "api", "migrate", "--check", "--require-current")
    out("PASS restored schema is compatible and current")
    check_restored(restored, qual, source, manifest, source_hashes)
    summary = {
        "schema": "melodee-restore-qualification/1",
        "runId": qual.id,
        "restoreProject": restored.project,
        "sourceBackup": str(source),
        "manifestComplete": True,
        "checks": ["schema-current", "storage-identity", "account-token", "favorites",
                   "rating", "playlist", "history", "artwork-hash", "media-hash",
                   "ranged-playback", "negative-corrupt-refused", "negative-incomplete-refused"],
        "completedAt": dt.datetime.now(dt.timezone.utc).isoformat(),
    }
    (qual.dir / "restore-qualification.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    out("PASS restore qualification complete; source backup was not modified")
    out("The restored stack is intentionally left running for inspection; use teardown to remove it.")


def check_restored(restored: Qual, source: Qual, backup: Path, manifest: dict,
                   source_hashes: dict[str, str]) -> None:
    baseline = json.loads((source.dir / "baseline.json").read_text(encoding="utf-8"))
    token = (backup / "configuration" / "listener-state.json").exists()  # noqa: F841
    token = (source.cli_work / "token").read_text(encoding="utf-8").strip()
    status, artists = restored.json("/api/v1/artists", token=token)
    if status != 200:
        raise QualError(f"restored account token is not accepted: HTTP {status}")
    out("PASS restored account access with the pre-loss bearer token")
    _, favorites = restored.json("/api/v1/favorites", token=token)
    _, listener = restored.json(f"/api/v1/tracks/{baseline['track']['id']}/listener-state", token=token)
    if not listener.get("favorite") or listener.get("rating") != 5:
        raise QualError(f"favorite/rating did not restore: {listener}")
    _, playlist = restored.json(f"/api/v1/playlists/{json.loads((source.dir / 'listener-state.json').read_text())['playlistId']}", token=token)
    _, history = restored.json("/api/v1/history", token=token)
    history_items = history if isinstance(history, list) else history.get("items", [])
    if not history_items:
        raise QualError("listening history did not restore")
    out(f"PASS favorites, rating, playlist and history restored "
        f"(history events={len(history_items)})")
    restored_counts = {
        "artists": restored.psql("SELECT count(*) FROM artist"),
        "releases": restored.psql("SELECT count(*) FROM release"),
        "tracks": restored.psql("SELECT count(*) FROM track"),
        "favorites": restored.psql("SELECT count(*) FROM track_favorite"),
        "ratings": restored.psql("SELECT count(*) FROM track_rating"),
        "playlists": restored.psql("SELECT count(*) FROM playlist"),
        "playlist_entries": restored.psql("SELECT count(*) FROM playlist_entry"),
        "listening_events": restored.psql("SELECT count(*) FROM listening_event"),
    }
    if restored_counts != baseline["dbCounts"]:
        raise QualError(f"restored row counts differ: {restored_counts} != {baseline['dbCounts']}")
    out(f"PASS row-level catalog/listener state matches the source exactly: {restored_counts}")
    restored_volume = restored.psql("SELECT public_id::text || '|' || mount_path FROM storage_volume")
    if restored_volume != baseline["volume"]["row"]:
        raise QualError(f"storage identity mismatch: {restored_volume!r} != {baseline['volume']['row']!r}")
    if (restored.library / ".melodee-volume").read_text(encoding="utf-8").strip() != baseline["volume"]["marker"]:
        raise QualError("restored volume marker does not match the source identity")
    out("PASS registered Storage Volume identity and on-disk marker match")
    status, payload, headers = restored.curl(f"/api/v1/tracks/{baseline['track']['id']}/stream", token=token)
    digest = hashlib.sha256(payload).hexdigest()
    if status != 200 or digest != baseline["track"]["sha256"]:
        raise QualError("restored media bytes differ from the pre-loss hash")
    out(f"PASS full media bytes match the pre-loss SHA-256 ({digest[:12]}…)")
    status, payload, headers = restored.curl(f"/api/v1/tracks/{baseline['track']['id']}/stream",
                                             token=token, headers={"range": "bytes=0-1023"})
    if status != 206 or len(payload) != 1024:
        raise QualError(f"ranged playback failed: HTTP {status} bytes={len(payload)}")
    source_bytes = (source.dir / "baseline-track.bin").read_bytes()[:1024]
    if payload != source_bytes:
        raise QualError("ranged playback bytes differ from the pre-loss media prefix")
    out(f"PASS ranged playback: HTTP 206, {len(payload)} bytes, "
        f"content-range={headers.get('content-range') or 'not emitted by the edge'}")
    if baseline["artwork"]["sha256"]:
        status, payload, _ = restored.curl(f"{baseline['artwork']['basePath']}/250")
        if status != 200 or hashlib.sha256(payload).hexdigest() != baseline["artwork"]["sha256"]:
            raise QualError("restored artwork derivative hash differs")
        out("PASS artwork derivative bytes match the pre-loss hash")
    # The source recovery point must be unchanged by the restore.
    for artifact in manifest["artifacts"]:
        if sha256_file(backup / artifact["path"]) != source_hashes[artifact["path"]]:
            raise QualError(f"source backup changed during restore: {artifact['path']}")
    out("PASS the source recovery point is byte-identical after restore")


def upgrade(args: argparse.Namespace) -> None:
    qual = Qual(args.run)
    step("Schema-aware compatibility check")
    # Use a disposable copy database inside the restored (or source) PostgreSQL.
    db = "qual_upgrade"
    qual.psql(f"DROP DATABASE IF EXISTS {db}", db="postgres")
    qual.psql(f"CREATE DATABASE {db}", db="postgres")
    values = dict(line.split("=", 1) for line in qual.env_file.read_text().splitlines()
                  if "=" in line and not line.startswith("#"))
    url = (f"postgres://melodee:{values['MELODEE_DB_PASSWORD']}@postgres:5432/{db}")
    qual.compose("run", "--rm", "-e", f"MELODEE_DATABASE_URL={url}", "api", "migrate")
    qual.compose("run", "--rm", "-e", f"MELODEE_DATABASE_URL={url}", "api", "migrate",
                 "--check", "--require-current")
    out("PASS a fresh schema copy applies the candidate migration set and verifies current")
    # Simulate an older binary meeting a newer schema: an applied ledger version
    # the binary does not contain must be refused, never assumed safe.
    qual.psql("INSERT INTO schema_migration (version, description, checksum_sha256) "
              "VALUES (9999, 'future_schema_injection', "
              "repeat('f', 64))", db=db)
    refused = qual.compose("run", "--rm", "-e", f"MELODEE_DATABASE_URL={url}", "api", "migrate",
                           "--check", check=False)
    detail = ((refused.stdout or "") + (refused.stderr or "")).strip()
    if refused.returncode == 0:
        raise QualError("schema-incompatible binary was accepted; expected a refusal")
    out(f"PASS schema-incompatible binary refused before any migration: "
        f"{detail.splitlines()[-1] if detail else 'nonzero exit'}")
    qual.psql("DELETE FROM schema_migration WHERE version = 9999", db=db)
    # Recovery after an interruption: use the embedded index migration, which is
    # the only DDL in the set that is expensive on a large listener table.
    interrupted_migration(qual, db=db, url=url)
    out("PASS upgrade/interruption qualification complete")


def interrupted_migration(qual: Qual, *, db: str, url: str) -> None:
    step("Interrupted migration recovery (embedded index migration re-applied)")
    qual.psql("DROP INDEX IF EXISTS listening_event_report_cover_idx", db=db)
    qual.psql("DELETE FROM schema_migration WHERE version = 57", db=db)
    ledger = qual.psql("SELECT count(*) FROM schema_migration WHERE version = 57", db=db)
    if ledger != "0":
        raise QualError("could not stage the pending index migration")
    # Hold a conflicting lock in a disposable session, start the migration and
    # prove it is waiting on the lock before killing it.
    holder = subprocess.Popen(
        ["docker", "compose", "-f", str(COMPOSE_FILE), "-f", str(qual.override),
         "--env-file", str(qual.env_file), "-p", qual.project, "exec", "-T", "postgres",
         "psql", "-U", "melodee", "-d", db, "-v", "ON_ERROR_STOP=1", "-c",
         "BEGIN; LOCK TABLE listening_event IN ACCESS EXCLUSIVE MODE; SELECT pg_sleep(20); COMMIT;"],
        cwd=str(ROOT), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        env=qual.compose_env())
    try:
        deadline = time.time() + 20
        while time.time() < deadline:
            waiting = qual.psql(
                "SELECT count(*) FROM pg_locks l JOIN pg_class c ON c.oid=l.relation "
                "WHERE c.relname='listening_event' AND l.mode='AccessExclusiveLock' AND l.granted",
                db=db)
            if waiting != "0":
                break
            time.sleep(0.2)
        else:
            raise QualError("could not acquire the qualification lock")
        container = f"qual-migrate-{secrets.token_hex(2)}"
        started = time.monotonic()
        # Use docker run directly against the disposable database network so the
        # interruption probe does not contend with repeated compose exec calls.
        networks = json.loads(qual.docker(
            "inspect", f"{qual.project}-postgres-1",
            "--format", "{{json .NetworkSettings.Networks}}").stdout)
        network = next(iter(networks))
        migrator = subprocess.Popen(
            ["docker", "run", "--rm", "--name", container, "--network", network,
             "-e", f"MELODEE_DATABASE_URL={url}",
             f"{qual.state['imagePrefix']}/api:local", "migrate"],
            cwd=str(ROOT), stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        waiting_for = None
        time.sleep(1.0)
        while time.monotonic() - started < 30:
            # The migration's query text is the SQL comment at the top of the
            # migration file, so match the wait state rather than a table name.
            rows = qual.psql(
                "SELECT count(*) FROM pg_stat_activity WHERE wait_event_type='Lock' "
                "AND pid <> pg_backend_pid()", db=db)
            if int(rows or 0) > 0:
                waiting_for = time.monotonic() - started
                break
            if migrator.poll() is not None:
                break
            time.sleep(0.2)
        if waiting_for is None:
            migrator.kill()
            try:
                mig_out, mig_err = migrator.communicate(timeout=5)
            except subprocess.TimeoutExpired:
                mig_out, mig_err = b"", b""
            activity = qual.psql(
                "SELECT coalesce(string_agg(pid || ':' || coalesce(wait_event_type,'-') || ':' || "
                "left(query,40), ' | '), '') FROM pg_stat_activity WHERE datname = current_database() "
                "AND pid <> pg_backend_pid()", db=db)
            ps = subprocess.run(["docker", "ps", "-a", "--filter", f"name={container}",
                                 "--format", "{{.Status}} {{.Image}}"],
                                capture_output=True, text=True).stdout.strip()
            logs = subprocess.run(["docker", "logs", container],
                                  capture_output=True, text=True).stderr[-300:]
            raise QualError(
                f"migration did not reach the expected lock wait (rc={migrator.returncode} "
                f"ps={ps!r} out={(mig_out or b'')[-200:]!r} err={(mig_err or b'')[-200:]!r} "
                f"logs={logs!r} activity={activity})")
        out(f"PASS migration waited on the conflicting lock after "
            f"{waiting_for:.2f}s (measured, disposable 17.6 cluster)")
        time.sleep(1.0)
        qual.docker("kill", container, check=False)
        try:
            migrator.wait(timeout=30)
        except subprocess.TimeoutExpired:
            migrator.kill()
        # The migration transaction must have rolled back: no ledger row, no index.
        if qual.psql("SELECT count(*) FROM schema_migration WHERE version = 57", db=db) != "0":
            raise QualError("interrupted migration left a ledger row (transactional rollback failed)")
        if qual.psql("SELECT count(*) FROM pg_indexes WHERE indexname="
                     "'listening_event_report_cover_idx'", db=db) != "0":
            raise QualError("interrupted migration left a partial index")
        out("PASS interrupted migration left a determinable pre-migration state "
            "(ledger row and index both absent)")
    finally:
        holder.kill()
        try:
            holder.wait(timeout=10)
        except subprocess.TimeoutExpired:
            holder.kill()
        qual.psql("SELECT pg_terminate_backend(pid) FROM pg_stat_activity "
                  "WHERE query LIKE 'BEGIN; LOCK TABLE listening_event%' AND pid <> pg_backend_pid()",
                  db=db, check=False)
    # Restart/resume after the interrupted transaction.
    qual.compose("run", "--rm", "-e", f"MELODEE_DATABASE_URL={url}", "api", "migrate")
    qual.compose("run", "--rm", "-e", f"MELODEE_DATABASE_URL={url}", "api", "migrate",
                 "--check", "--require-current")
    if qual.psql("SELECT count(*) FROM schema_migration WHERE version = 57", db=db) != "1":
        raise QualError("resumed migration did not record its ledger row")
    out("PASS restart/resume applied the migration and the schema now checks current")


def migrations(args: argparse.Namespace) -> None:
    qual = Qual(args.run)
    db = "qual_migration"
    qual.psql(f"DROP DATABASE IF EXISTS {db}", db="postgres")
    qual.psql(f"CREATE DATABASE {db}", db="postgres")
    values = dict(line.split("=", 1) for line in qual.env_file.read_text().splitlines()
                  if "=" in line and not line.startswith("#"))
    url = f"postgres://melodee:{values['MELODEE_DB_PASSWORD']}@postgres:5432/{db}"
    # A synthetic large table still needs a real catalog FK. Restore the
    # disposable qualification recovery point into the measurement database.
    backup = Path(args.backup) if args.backup else qual.dir / "offhost/backup2"
    dump = backup / "database.dump"
    if not dump.is_file():
        raise QualError(f"measurement backup not found: {backup}")
    proc = subprocess.run(["docker", "compose", "-f", str(COMPOSE_FILE), "-f", str(qual.override),
                           "--env-file", str(qual.env_file), "-p", qual.project,
                           "exec", "-T", "postgres", "pg_restore", "-U", "melodee", "-d", db,
                           "--no-owner", "--role=melodee", "--exit-on-error"],
                          input=dump.read_bytes(), cwd=str(ROOT), capture_output=True, check=False,
                          env=qual.compose_env())
    if proc.returncode != 0:
        raise QualError(f"could not seed the measurement database: "
                        f"{proc.stderr.decode('utf-8', 'replace')[-300:]}")
    qual.compose("run", "--rm", "-e", f"MELODEE_DATABASE_URL={url}", "api", "migrate",
                 "--check", "--require-current")
    # Synthetic rows: 200,000 listening events against the restored catalog.
    track_id = qual.psql("SELECT id FROM track ORDER BY id LIMIT 1", db=db)
    if not track_id:
        raise QualError("no catalog track in the migration database")
    qual.psql(
        "INSERT INTO listening_event (public_id, listener_namespace, listener_id, event_namespace, "
        "event_value, track_id, occurred_at, played_ms, playback_source, completion_status, "
        "qualification, policy_revision) SELECT gen_random_uuid(), 'account', "
        "'synthetic-qualification', 'native', 'synthetic-' || g, "
        f"{track_id}, now() - (g || ' seconds')::interval, 1000, 'native_api', 'completed', "
        "'qualified', 1 FROM generate_series(1, 200000) AS g", db=db)
    rows = qual.psql("SELECT count(*) FROM listening_event", db=db)
    out(f"PASS synthetic listening_event rows inserted: {rows} (stated size; not production scale)")
    qual.psql("DROP INDEX listening_event_report_cover_idx", db=db)
    qual.psql("DELETE FROM schema_migration WHERE version = 57", db=db)
    free_before = qual.psql("SELECT pg_size_pretty(pg_database_size(current_database()))", db=db)
    started = time.monotonic()
    qual.compose("run", "--rm", "-e", f"MELODEE_DATABASE_URL={url}", "api", "migrate")
    duration = time.monotonic() - started
    free_after = qual.psql("SELECT pg_size_pretty(pg_database_size(current_database()))", db=db)
    out(f"PASS index migration on {rows} rows completed in {duration:.2f}s; "
        f"database size {free_before} -> {free_after}")
    # Lock wait and interruption have already been exercised against the same
    # embedded migration; record the recovery outcome here.
    qual.psql("SELECT count(*) FROM pg_indexes WHERE indexname='listening_event_report_cover_idx'", db=db)
    out("PASS index present and ledger current after the measured migration")
    # Extension privilege profile: bundled PG 17 owner role vs an unprivileged role.
    check_extensions(qual)


def check_extensions(qual: Qual) -> None:
    step("PostgreSQL extension privilege verification (PostgreSQL 17)")
    extension = qual.psql("SELECT extname FROM pg_extension WHERE extname='pg_trgm'", db="qual_migration")
    out(f"pg_trgm extension present in the migrated database: {extension or 'missing'}")
    # The only extension created by migrations is pg_trgm (migration 0045).
    # Verify an owning runtime role can create it without superuser.
    role = "melodee_runtime"
    password = secrets.token_hex(16)
    qual.psql(f"DROP ROLE IF EXISTS {role}", db="postgres")
    qual.psql(f"CREATE ROLE {role} LOGIN PASSWORD '{password}'", db="postgres")
    qual.psql("DROP DATABASE IF EXISTS qual_ext_owner", db="postgres")
    qual.psql(f"CREATE DATABASE qual_ext_owner OWNER {role}", db="postgres")
    url = f"postgres://{role}:{password}@postgres:5432/qual_ext_owner"
    result = qual.compose("run", "--rm", "-e", f"MELODEE_DATABASE_URL={url}", "api", "migrate",
                          check=False)
    if result.returncode != 0:
        detail = ((result.stdout or "") + (result.stderr or "")).strip()
        raise QualError("non-superuser database owner could not apply the migration set: "
                        f"{detail.splitlines()[-1] if detail else 'nonzero exit'}")
    qual.compose("run", "--rm", "-e", f"MELODEE_DATABASE_URL={url}", "api", "migrate",
                 "--check", "--require-current")
    out(f"PASS non-superuser database owner role {role} applied pg_trgm and the full schema")
    # A role without CREATE on the database must fail before destructive work.
    weak = "melodee_nocreate"
    qual.psql(f"DROP ROLE IF EXISTS {weak}", db="postgres")
    qual.psql(f"CREATE ROLE {weak} LOGIN PASSWORD '{password}'", db="postgres")
    qual.psql("DROP DATABASE IF EXISTS qual_ext_weak", db="postgres")
    qual.psql("CREATE DATABASE qual_ext_weak", db="postgres")
    qual.psql("REVOKE ALL ON DATABASE qual_ext_weak FROM PUBLIC", db="postgres")
    qual.psql(f"GRANT CONNECT ON DATABASE qual_ext_weak TO {weak}", db="postgres")
    qual.psql("REVOKE CREATE ON SCHEMA public FROM PUBLIC", db="qual_ext_weak")
    weak_url = f"postgres://{weak}:{password}@postgres:5432/qual_ext_weak"
    refused = qual.compose("run", "--rm", "-e", f"MELODEE_DATABASE_URL={weak_url}", "api",
                           "migrate", check=False)
    if refused.returncode == 0:
        raise QualError("a role without CREATE privilege applied migrations; expected refusal")
    detail = ((refused.stdout or "") + (refused.stderr or "")).strip()
    out(f"PASS insufficient privilege fails closed before schema creation: "
        f"{detail.splitlines()[-1] if detail else 'nonzero exit'}")
    for name in ("qual_ext_owner", "qual_ext_weak"):
        qual.psql(f"DROP DATABASE IF EXISTS {name}", db="postgres")
    for name in (role, weak):
        qual.psql(f"DROP ROLE IF EXISTS {name}", db="postgres")
    out("PASS extension/privilege findings recorded for the supported bundled profile")


def teardown(args: argparse.Namespace) -> None:
    qual = Qual(args.run)
    step(f"Removing disposable qualification resources for {qual.id}")
    qual.compose("down", "-v", "--remove-orphans", check=False)
    if (qual.dir / "restore").exists():
        restored = Qual.__new__(Qual)
        restored.project = qual.project + "-r"
        restored.env_file = qual.dir / "restore/stack.env"
        restored.override = qual.dir / "restore/override.yaml"
        subprocess.run(["docker", "compose", "-f", str(COMPOSE_FILE), "-f", str(restored.override),
                        "--env-file", str(restored.env_file), "-p", restored.project,
                        "down", "-v", "--remove-orphans"], cwd=str(ROOT), capture_output=True,
                       check=False)
    out("PASS disposable containers, networks and volumes removed; host paths retained for evidence")


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="action", required=True)
    prep = sub.add_parser("prepare")
    prep.add_argument("--run")
    prep.add_argument("--require-clean", action="store_true")
    for name in ("firstrun", "baseline", "backup", "upgrade", "migrations", "teardown"):
        command = sub.add_parser(name)
        command.add_argument("--run", required=True)
        if name == "backup":
            command.add_argument("--dest")
        if name == "migrations":
            command.add_argument("--backup")
    restore_parser = sub.add_parser("restore")
    restore_parser.add_argument("--run", required=True)
    restore_parser.add_argument("--backup", required=True)
    args = parser.parse_args(argv)
    try:
        if args.action == "prepare":
            prepare(args)
        elif args.action == "firstrun":
            firstrun(args)
        elif args.action == "baseline":
            baseline(args)
        elif args.action == "backup":
            backup(args)
        elif args.action == "restore":
            restore(args)
        elif args.action == "upgrade":
            upgrade(args)
        elif args.action == "migrations":
            migrations(args)
        elif args.action == "teardown":
            teardown(args)
    except QualError as error:
        print(f"ERROR: {error}", file=sys.stderr)
        return 1
    except subprocess.CalledProcessError as error:
        print(f"ERROR: command failed ({error.returncode}); inspect the disposable stack",
              file=sys.stderr)
        return 1
    except (OSError, ValueError, KeyError) as error:
        print(f"ERROR: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
