#!/usr/bin/env python3
"""Operator backup, verification and restore for a Melodee Compose deployment.

A database dump alone is not a recovery point. This tool captures, in one
quiesced window:

* a custom-format PostgreSQL dump;
* the private API state volume (identity, keys and protected objects);
* the mounted library/artwork volume (including the volume marker);
* the exact configuration, TLS material, version lock and Compose inputs;
* a self-describing manifest with the schema identity, volume identity, sizes
  and SHA-256 checksums.

The manifest is written as ``incomplete`` first and atomically becomes
``complete`` only after every artifact has been written and hashed. An
interrupted backup is therefore unusable and can never replace a valid recovery
point. ``verify`` re-hashes every artifact; ``restore`` refuses anything that is
not complete before it creates a target.

Restore always targets a **new** Compose project and new host paths. It never
deletes, adopts or writes to the source installation or the source backup.
Stop the old environment before starting the restored one if both use the same
host port.

Usage::

    python3 scripts/recovery.py backup  --project melodee --dest /backups/melodee-...
    python3 scripts/recovery.py verify  --backup /backups/melodee-...
    python3 scripts/recovery.py restore --backup /backups/melodee-... \\
        --dest-dir /srv/melodee-restore --project melodee-restore \\
        --library /srv/melodee-restore/library --inbound /srv/melodee-restore/library/inbound \\
        --tls /srv/melodee-restore/tls

External PostgreSQL restore additionally requires a pre-provisioned, empty target
database and credentials supplied only through environment variables::

    MELODEE_RESTORE_ADMIN_DATABASE_URL=... MELODEE_RESTORE_APP_DATABASE_URL=... \
    python3 scripts/recovery.py restore --backup ... --dest-dir ... --project ... \
        --library ... --inbound ... --tls ... --target-database melodee_restore

The commands are intentionally explicit about host paths and project names; they
do not guess or reuse an existing installation.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import os
import re
import secrets
import stat
import subprocess
import sys
import tarfile
import time
from pathlib import Path
from urllib.parse import parse_qsl, unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
SCHEMA = "melodee-recovery-point/1"


class RecoveryError(Exception):
    """An operator-facing failure; never includes secret values."""


def out(message: str = "") -> None:
    print(message, flush=True)


def step(message: str) -> None:
    print(f"\n==> {message}", flush=True)


def sha256_file(path: Path) -> str:
    with path.open("rb") as handle:
        return hashlib.file_digest(handle, "sha256").hexdigest()


def read_env_file(path: Path) -> dict[str, str]:
    if path.is_symlink() or not path.is_file():
        raise RecoveryError(f"env file is missing or not a regular file: {path}")
    if stat.S_IMODE(path.stat().st_mode) & 0o077:
        raise RecoveryError(f"env file must be private (chmod 600): {path}")
    values = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        key, sep, value = line.partition("=")
        if not sep or not key or key in values:
            raise RecoveryError(f"invalid env entry in {path.name}")
        values[key] = value
    return values


def write_private(path: Path, content: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8")
    path.chmod(0o600)


def require_client_image(image: str) -> str:
    if not image:
        raise RecoveryError("external mode requires a PostgreSQL client image; configure "
                            "MELODEE_DB_CLIENT_IMAGE or record one in the recovery point")
    result = subprocess.run(["docker", "image", "inspect", image],
                            capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise RecoveryError(f"PostgreSQL client image is not present locally: {image}; "
                            "pull the configured immutable image before backup/restore")
    return image


def client_environment(values: dict[str, str], url: str) -> tuple[dict[str, str], list[str]]:
    parsed = urlsplit(url)
    target = parse_target(url)
    environment = {**os.environ, **values}
    for key in ("MELODEE_DATABASE_URL", "MELODEE_DB_ADMIN_URL", "MELODEE_DB_APP_URL",
                "MELODEE_DB_PASSWORD", "MELODEE_APP_DB_PASSWORD"):
        environment.pop(key, None)
    pg_host = ("host.docker.internal"
               if target["host"] in {"127.0.0.1", "localhost", "::1"} else target["host"])
    environment.update({
        "PGHOST": pg_host,
        "PGPORT": str(target["port"]),
        "PGDATABASE": target["database"],
        "PGUSER": target["user"],
        "PGCONNECT_TIMEOUT": "15",
    })
    password = unquote(parsed.password or "")
    if password:
        environment["PGPASSWORD"] = password
    mapping = {"sslmode": "PGSSLMODE", "sslrootcert": "PGSSLROOTCERT",
               "sslcert": "PGSSLCERT", "sslkey": "PGSSLKEY",
               "connect_timeout": "PGCONNECT_TIMEOUT", "application_name": "PGAPPNAME",
               "options": "PGOPTIONS", "target_session_attrs": "PGTARGETSESSIONATTRS"}
    mounts: list[str] = ["--add-host", "host.docker.internal:host-gateway"]
    for key, value in parse_qsl(parsed.query, keep_blank_values=True):
        if key in mapping:
            environment[mapping[key]] = value
    if target.get("sslrootcert"):
        ca = Path(values.get("MELODEE_DB_TLS_CA_PATH", "./config/db")).resolve()
        if not ca.is_dir():
            raise RecoveryError("MELODEE_DB_TLS_CA_PATH is missing; cannot mount the configured "
                                "PostgreSQL CA certificate")
        mounts += ["-v", f"{ca}:/etc/melodee-db:ro"]
    return environment, mounts


def client_run(values: dict[str, str], image: str, url: str, command: list[str], *,
               binary: bool = False, input_bytes: bytes | None = None,
               check: bool = True) -> subprocess.CompletedProcess:
    image = require_client_image(image)
    environment, mounts = client_environment(values, url)
    args = ["docker", "run", "--rm", "-i", *mounts,
            "--env", "PGHOST", "--env", "PGPORT", "--env", "PGDATABASE", "--env", "PGUSER",
            "--env", "PGCONNECT_TIMEOUT", "--env", "PGPASSWORD", "--env", "PGSSLMODE",
            "--env", "PGSSLROOTCERT", "--env", "PGSSLCERT", "--env", "PGSSLKEY",
            "--env", "PGAPPNAME", "--env", "PGOPTIONS", "--env", "PGTARGETSESSIONATTRS",
            image, *command]
    pipe_binary = isinstance(input_bytes, (bytes, bytearray))
    result = subprocess.run(args, input=input_bytes, capture_output=True, check=False,
                            text=not binary and not pipe_binary, env=environment)
    if check and result.returncode != 0:
        detail = result.stderr if isinstance(result.stderr, str) else \
            result.stderr.decode("utf-8", "replace")
        raise RecoveryError(f"PostgreSQL client command failed: "
                            f"{(detail or '').strip().splitlines()[-1] if detail else 'no output'}")
    return result


def client_scalar(values: dict[str, str], image: str, url: str, sql: str) -> str:
    result = client_run(values, image, url, ["psql", "-tAc", sql])
    return (result.stdout or "").strip()


class Deployment:
    """A Compose deployment addressed by explicit files, project and paths."""

    def __init__(self, *, compose_files: list[Path], env_file: Path, project: str,
                 library: Path, tls: Path, api_volume: str | None = None,
                 postgres_service: str = "postgres", api_service: str = "api",
                 db_user: str = "melodee", db_name: str = "melodee",
                 client_image: str | None = None):
        self.compose_files = list(compose_files)
        self.env_file = env_file
        self.values = read_env_file(env_file)
        self.project = project
        self.library = library
        self.tls = tls
        self.api_volume = api_volume or f"{project}_api-data"
        self.postgres_service = postgres_service
        self.api_service = api_service
        self.db_user = db_user
        self.db_name = db_name
        self.mode = self.values.get("MELODEE_DATABASE_MODE", "bundled")
        self.admin_url = self.values.get("MELODEE_DB_ADMIN_URL", "")
        self.app_url = self.values.get("MELODEE_DB_APP_URL", "")
        self.client_image = (client_image or self.values.get("MELODEE_DB_CLIENT_IMAGE")
                             or self.values.get("MELODEE_POSTGRES_IMAGE", ""))
        if self.mode == "external":
            overlay = ROOT / "compose.external.yaml"
            if overlay not in self.compose_files:
                self.compose_files.append(overlay)
            if not self.admin_url or not self.app_url:
                raise RecoveryError("external mode requires MELODEE_DB_ADMIN_URL and "
                                    "MELODEE_DB_APP_URL in the env file")
            # The configured URL is authoritative for the database name.
            self.db_name = parse_target(self.admin_url)["database"]

    @property
    def hostname(self) -> str:
        return self.values.get("MELODEE_HOSTNAME") or self.values.get("MELODEE_DEV_HOSTNAME", "")

    @property
    def database_target(self) -> str:
        """Credential-free host:port/database for manifests and messages."""
        return database_target(self.admin_url or
                               f"postgres://{self.db_user}@postgres:5432/{self.db_name}")

    def env(self) -> dict[str, str]:
        return {**os.environ, **self.values}

    def compose(self, *args: str, check: bool = True, binary: bool = False,
                input_bytes: bytes | None = None,
                env: dict[str, str] | None = None) -> subprocess.CompletedProcess:
        command = ["docker", "compose"]
        for path in self.compose_files:
            command += ["-f", str(path)]
        command += ["--env-file", str(self.env_file), "-p", self.project, *args]
        result = subprocess.run(command, cwd=str(ROOT), capture_output=True, check=False,
                                input=input_bytes, text=not binary,
                                env=env or self.env())
        if check and result.returncode != 0:
            detail = result.stderr if isinstance(result.stderr, str) else \
                result.stderr.decode("utf-8", "replace")
            raise RecoveryError(f"compose {' '.join(args)} failed: "
                                f"{(detail or '').strip().splitlines()[-1] if detail else 'no output'}")
        return result

    def require_client_image(self) -> str:
        return require_client_image(self.client_image)

    def client_environment(self, url: str) -> tuple[dict[str, str], list[str]]:
        return client_environment(self.values, url)

    def client(self, url: str, command: list[str], *, binary: bool = False,
               input_bytes: bytes | None = None, check: bool = True) -> subprocess.CompletedProcess:
        return client_run(self.values, self.client_image, url, command, binary=binary,
                          input_bytes=input_bytes, check=check)

    def psql(self, sql: str, *, check: bool = True, url: str | None = None) -> str:
        if self.mode == "external":
            result = self.client(url or self.admin_url, ["psql", "-tAc", sql], check=check)
        else:
            result = self.compose("exec", "-T", self.postgres_service, "psql", "-U", self.db_user,
                                  "-d", self.db_name, "-tAc", sql, check=check)
        return (result.stdout or "").strip()

    def pg_dump(self) -> bytes:
        if self.mode == "external":
            result = self.client(self.admin_url, ["pg_dump", "-Fc", "-d", self.db_name],
                                 binary=True)
            return result.stdout or b""
        result = self.compose("exec", "-T", self.postgres_service, "pg_dump",
                              "-U", self.db_user, "-d", self.db_name, "-Fc", binary=True)
        if result.returncode != 0:
            detail = result.stderr.decode("utf-8", "replace").strip().splitlines()
            raise RecoveryError(f"pg_dump failed: {detail[-1] if detail else 'no output'}")
        return result.stdout or b""

    def pg_restore(self, dump: bytes, *, url: str | None = None) -> None:
        if self.mode == "external":
            self.client(url or self.admin_url,
                        ["pg_restore", "--no-owner", "--no-privileges", "--exit-on-error",
                         "-d", self.db_name], input_bytes=dump)
            return
        restored = self.compose("exec", "-T", self.postgres_service, "pg_restore",
                                "-U", self.db_user, "-d", self.db_name,
                                "--no-owner", f"--role={self.db_user}", "--exit-on-error",
                                binary=True, input_bytes=dump)
        if restored.returncode != 0:
            detail = restored.stderr.decode("utf-8", "replace").strip().splitlines()
            raise RecoveryError(f"pg_restore failed: {detail[-1] if detail else 'no output'}")

    def wait_ready(self, timeout: int = 240) -> None:
        deadline = time.time() + timeout
        last = ""
        while time.time() < deadline:
            result = self.compose("exec", "-T", self.api_service, "curl", "-fsS",
                                  "http://127.0.0.1:8080/readyz", check=False)
            if result.returncode == 0:
                out(f"readiness: {(result.stdout or '').strip()}")
                return
            last = (result.stderr or result.stdout or "").strip().splitlines()[-1:] or ['']
            last = last[0]
            time.sleep(3)
        raise RecoveryError(f"restored API did not become ready within {timeout}s ({last})")


def parse_target(url: str) -> dict:
    """Credential-free PostgreSQL target; raises without echoing the URL."""
    if not url:
        raise RecoveryError("a PostgreSQL connection URL is required")
    try:
        parsed = urlsplit(url)
        port = parsed.port
    except ValueError as error:
        raise RecoveryError(f"invalid PostgreSQL connection URL: {error}") from error
    if parsed.scheme not in {"postgres", "postgresql"} or not parsed.hostname:
        raise RecoveryError("PostgreSQL URL must use postgres:// or postgresql:// and name a host")
    database = unquote(parsed.path.lstrip("/"))
    if not database or "/" in database:
        raise RecoveryError("PostgreSQL URL must name exactly one database")
    user = unquote(parsed.username or "")
    if not user:
        raise RecoveryError("PostgreSQL URL must include a database user")
    query = dict(parse_qsl(parsed.query, keep_blank_values=True))
    sslmode = query.get("sslmode")
    if sslmode is not None and sslmode not in {"disable", "allow", "prefer", "require",
                                               "verify-ca", "verify-full"}:
        raise RecoveryError("PostgreSQL URL has an invalid sslmode")
    sslrootcert = query.get("sslrootcert")
    if sslrootcert is not None and not sslrootcert.startswith("/etc/melodee-db/"):
        raise RecoveryError("PostgreSQL sslrootcert must be below /etc/melodee-db/ so the "
                            "certificate directory can be mounted deterministically")
    return {"host": parsed.hostname, "port": port or 5432, "database": database,
            "user": user, "sslrootcert": sslrootcert}


def database_target(url: str) -> str:
    try:
        target = parse_target(url)
    except RecoveryError:
        return "<invalid database URL>"
    return f'{target["host"]}:{target["port"]}/{target["database"]}'


def artifact_list(root: Path) -> list[dict]:
    return [{"path": str(path.relative_to(root)), "size": path.stat().st_size,
             "sha256": sha256_file(path)}
            for path in sorted(p for p in root.rglob("*") if p.is_file())
            if path.name != "manifest.json"]


def verify_recovery_point(root: Path, *, allow_incomplete: bool = False) -> dict:
    manifest_path = root / "manifest.json"
    if not manifest_path.is_file():
        raise RecoveryError("manifest.json is missing; not a recovery point")
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    if manifest.get("schema") != SCHEMA:
        raise RecoveryError(f"unsupported recovery-point schema {manifest.get('schema')!r}")
    if manifest.get("status") != "complete" and not allow_incomplete:
        raise RecoveryError("recovery point is incomplete; refusing to use it")
    for artifact in manifest.get("artifacts", []):
        path = root / artifact["path"]
        if not path.is_file():
            raise RecoveryError(f"recorded artifact is missing: {artifact['path']}")
        if path.stat().st_size != artifact["size"]:
            raise RecoveryError(f"artifact size changed: {artifact['path']}")
        if sha256_file(path) != artifact["sha256"]:
            raise RecoveryError(f"artifact checksum mismatch: {artifact['path']}")
    for required in ("database.dump", "api-data.tar", "library.tar", "configuration/env"):
        if not (root / required).is_file():
            raise RecoveryError(f"required recovery artifact is missing: {required}")
    if not allow_incomplete:
        listed = {item["path"] for item in manifest["artifacts"]}
        present = {str(path.relative_to(root)) for path in root.rglob("*") if path.is_file()}
        unexpected = present - listed - {"manifest.json"}
        if unexpected:
            raise RecoveryError(f"unrecorded files in recovery point: {sorted(unexpected)[:5]}")
    return manifest


def backup(args: argparse.Namespace) -> None:
    target = Path(args.dest).resolve()
    if target.exists() and any(target.iterdir()):
        raise RecoveryError(f"backup destination is not empty: {target}")
    target.mkdir(parents=True, mode=0o700)
    target.chmod(0o700)
    deployment = Deployment(
        compose_files=[Path(p) for p in args.compose],
        env_file=Path(args.env_file), project=args.project,
        library=Path(args.library), tls=Path(args.tls),
        api_volume=args.api_volume, postgres_service=args.postgres_service,
        api_service=args.api_service, db_user=args.db_user, db_name=args.db_name,
    )
    if not deployment.library.is_dir() or not deployment.tls.is_dir():
        raise RecoveryError("library and TLS paths must be existing directories")
    step("Quiescing application writers")
    deployment.compose("stop", deployment.api_service)
    running = deployment.compose("ps", "--status", "running", "--services").stdout.split()
    if deployment.api_service in running:
        raise RecoveryError(f"{deployment.api_service} is still running; refusing an inconsistent backup")
    out(f"PASS {deployment.api_service} writer stopped")
    step("Capturing PostgreSQL (custom format) and identity state")
    if deployment.mode == "external":
        server_major = int(deployment.psql(
            "SELECT current_setting('server_version_num')::int / 10000"))
        version = deployment.client(deployment.admin_url, ["pg_dump", "--version"])
        match = re.search(r"(\d+)\.", version.stdout or "")
        client_major = int(match.group(1)) if match else 0
        if client_major < server_major:
            raise RecoveryError(f"configured pg_dump client major {client_major} cannot dump "
                                f"server major {server_major}; set MELODEE_DB_CLIENT_IMAGE")
    dump = target / "database.dump"
    payload = deployment.pg_dump()
    if not payload:
        raise RecoveryError("pg_dump produced no output")
    dump.write_bytes(payload)
    dump.chmod(0o600)
    out(f"PASS database dump: {dump.stat().st_size} bytes")
    subprocess.run(["docker", "run", "--rm", "-v", f"{deployment.api_volume}:/src:ro",
                    "-v", f"{target}:/dst", "alpine:3.22", "sh", "-c",
                    "tar -C /src -cf /dst/api-data.tar . && chmod 600 /dst/api-data.tar && "
                    f"chown {os.getuid()}:{os.getgid()} /dst/api-data.tar"],
                   check=True, capture_output=True)
    (target / "api-data.tar").chmod(0o600)
    with tarfile.open(target / "library.tar", "w") as archive:
        archive.add(deployment.library, arcname="library")
    (target / "library.tar").chmod(0o600)
    marker_path = deployment.library / ".melodee-volume"
    marker = marker_path.read_text(encoding="utf-8").strip() if marker_path.is_file() else ""
    out(f"PASS API identity volume and library/artwork volume archived (marker: {marker or 'missing'})")
    step("Capturing exact configuration and schema identity")
    config = target / "configuration"
    config.mkdir(mode=0o700)
    write_private(config / "env", deployment.env_file.read_text(encoding="utf-8"))
    compose_copies = []
    for path in deployment.compose_files:
        destination = config / f"compose-{len(compose_copies)}.yaml"
        destination.write_text(path.read_text(encoding="utf-8"), encoding="utf-8")
        destination.chmod(0o600)
        compose_copies.append(str(path))
    optional = ROOT / "config/api.env"
    if optional.is_file():
        write_private(config / "provider.env", optional.read_text(encoding="utf-8"))
    if deployment.mode == "external":
        ca_value = Path(deployment.values.get("MELODEE_DB_TLS_CA_PATH", "./config/db"))
        if not ca_value.is_absolute():
            ca_value = ROOT / ca_value
        if ca_value.is_dir():
            ca_target = config / "db-ca"
            ca_target.mkdir(mode=0o700)
            for item in ca_value.rglob("*"):
                if item.is_file():
                    relative = item.relative_to(ca_value)
                    destination_file = ca_target / relative
                    destination_file.parent.mkdir(parents=True, exist_ok=True)
                    destination_file.write_bytes(item.read_bytes())
                    destination_file.chmod(0o600)
    for name in ("versions.lock.json", "VERSION"):
        source = ROOT / name
        if source.is_file():
            (config / name).write_text(source.read_text(encoding="utf-8"), encoding="utf-8")
            (config / name).chmod(0o600)
    (config / "tls").mkdir(mode=0o700)
    for name in ("fullchain.pem", "privkey.pem"):
        source = deployment.tls / name
        if not source.is_file():
            raise RecoveryError(f"TLS file is missing: {name}")
        (config / "tls" / name).write_bytes(source.read_bytes())
        (config / "tls" / name).chmod(0o600 if name == "privkey.pem" else 0o644)
    manifest = {
        "schema": SCHEMA,
        "status": "incomplete",
        "createdAt": dt.datetime.now(dt.timezone.utc).isoformat(),
        "project": deployment.project,
        "hostname": deployment.hostname,
        "composeFiles": compose_copies,
        "databaseMode": deployment.mode,
        "databaseTarget": deployment.database_target,
        "databaseName": parse_target(deployment.admin_url).get("database")
                        if deployment.mode == "external" else deployment.db_name,
        "databaseHost": parse_target(deployment.admin_url).get("host")
                        if deployment.mode == "external" else "postgres",
        "clientImage": deployment.client_image or None,
        "schemaState": {
            "applied": deployment.psql("SELECT count(*) FROM schema_migration"),
            "maxVersion": deployment.psql("SELECT max(version) FROM schema_migration"),
            "serverVersion": deployment.psql("SHOW server_version"),
            "serverMajor": deployment.psql(
                "SELECT current_setting('server_version_num')::int / 10000"),
        },
        "volumeMarker": marker,
        "rowCounts": {
            "artists": deployment.psql("SELECT count(*) FROM artist"),
            "releases": deployment.psql("SELECT count(*) FROM release"),
            "tracks": deployment.psql("SELECT count(*) FROM track"),
            "accounts": deployment.psql("SELECT count(*) FROM account"),
            "listeningEvents": deployment.psql("SELECT count(*) FROM listening_event"),
        },
        "artifacts": [],
    }
    write_private(target / "manifest.json", json.dumps(manifest, indent=2) + "\n")
    manifest["artifacts"] = artifact_list(target)
    manifest["status"] = "complete"
    manifest["completedAt"] = dt.datetime.now(dt.timezone.utc).isoformat()
    temporary = target / "manifest.json.tmp"
    write_private(temporary, json.dumps(manifest, indent=2) + "\n")
    temporary.replace(target / "manifest.json")
    verify_recovery_point(target)
    deployment.compose("start", deployment.api_service)
    out(f"PASS recovery point complete: {target}")
    out(f"     schema {manifest['schemaState']}, rows {manifest['rowCounts']}")
    out("     Keep an independent off-host copy; this command does not transfer it.")


def verify(args: argparse.Namespace) -> None:
    manifest = verify_recovery_point(Path(args.backup).resolve())
    out(f"PASS recovery point verified: {len(manifest['artifacts'])} artifacts, "
        f"schema {manifest['schemaState']}, volume {manifest['volumeMarker'] or 'missing'}")


def restore(args: argparse.Namespace) -> None:
    source = Path(args.backup).resolve()
    step(f"Validating {source} before creating anything")
    manifest = verify_recovery_point(source)
    out("PASS recovery point is complete and every checksum matches")
    original = dict(line.split("=", 1) for line in
                    (source / "configuration/env").read_text(encoding="utf-8").splitlines()
                    if "=" in line and not line.startswith("#"))
    mode = manifest.get("databaseMode") or original.get("MELODEE_DATABASE_MODE", "bundled")
    if mode == "external":
        restore_external(args, source, manifest, original)
        return
    destination = Path(args.dest_dir).resolve()
    if destination.exists() and any(destination.iterdir()):
        raise RecoveryError(f"restore destination is not empty: {destination}")
    if deployment_exists(args.project):
        raise RecoveryError(f"Compose project {args.project} already owns resources; choose a new project")
    destination.mkdir(parents=True, mode=0o700)
    destination.chmod(0o700)
    library = Path(args.library).resolve()
    inbound = Path(args.inbound).resolve()
    tls = Path(args.tls).resolve()
    for path in (library, inbound):
        path.mkdir(parents=True, mode=0o2770)
        path.chmod(0o2770)
    tls.mkdir(parents=True, mode=0o700)
    for name in ("fullchain.pem", "privkey.pem"):
        (tls / name).write_bytes((source / "configuration/tls" / name).read_bytes())
        (tls / name).chmod(0o600 if name == "privkey.pem" else 0o644)
    if args.hostname and args.hostname != manifest.get("hostname"):
        raise RecoveryError("hostname change requires new TLS/WebAuthn qualification; restore the "
                            "same hostname or perform a separately documented origin migration")
    env = dict(original)
    env.update({
        "COMPOSE_PROJECT_NAME": args.project,
        "MELODEE_DB_PASSWORD": secrets.token_hex(32),
        "MELODEE_APP_DB_PASSWORD": secrets.token_hex(32),
        "MELODEE_LIBRARY_PATH": str(library),
        "MELODEE_INBOUND_PATH": str(inbound),
        "MELODEE_TLS_PATH": str(tls),
    })
    for item in args.set_env or []:
        key, sep, value = item.partition("=")
        if not sep or not key:
            raise RecoveryError("--set-env values must be KEY=VALUE")
        env[key] = value
    env_file = destination / "restore.env"
    write_private(env_file, "".join(f"{key}={value}\n" for key, value in env.items()))
    deployment = Deployment(
        compose_files=[Path(p) for p in args.compose], env_file=env_file, project=args.project,
        library=library, tls=tls, api_volume=args.api_volume or f"{args.project}-api-data",
        postgres_service=args.postgres_service, api_service=args.api_service,
        db_user=args.db_user, db_name=args.db_name,
    )
    step("Restoring into the new project and paths")
    deployment.compose("up", "-d", deployment.postgres_service)
    deadline = time.time() + 120
    while time.time() < deadline:
        result = deployment.compose("exec", "-T", deployment.postgres_service, "pg_isready",
                                    "-U", deployment.db_user, "-d", deployment.db_name, check=False)
        if result.returncode == 0:
            break
        time.sleep(2)
    else:
        raise RecoveryError("restored PostgreSQL did not become ready")
    restored = deployment.compose("exec", "-T", deployment.postgres_service, "pg_restore",
                                  "-U", deployment.db_user, "-d", deployment.db_name,
                                  "--no-owner", f"--role={deployment.db_user}", "--exit-on-error",
                                  binary=True, input_bytes=(source / "database.dump").read_bytes())
    if restored.returncode != 0:
        detail = restored.stderr.decode("utf-8", "replace").strip().splitlines()
        raise RecoveryError(f"pg_restore failed: {detail[-1] if detail else 'no output'}")
    subprocess.run(["docker", "run", "--rm", "-v", f"{deployment.api_volume}:/dst",
                    "-v", f"{source}:/src:ro", "alpine:3.22", "tar", "-C", "/dst",
                    "-xf", "/src/api-data.tar"], check=True, capture_output=True)
    with tarfile.open(source / "library.tar") as archive:
        archive.extractall(destination, filter="data")
    # The archive root is "library"; move it to the requested absolute path.
    extracted = destination / "library"
    if extracted != library:
        if library.exists() and any(library.iterdir()):
            raise RecoveryError(f"library destination is not empty: {library}")
        for child in extracted.iterdir():
            child.rename(library / child.name)
        extracted.rmdir()
    for path in (library, inbound):
        path.chmod(0o2770)
    deployment.compose("up", "-d")
    deployment.wait_ready()
    deployment.compose("run", "--rm", "--no-deps", deployment.api_service, "migrate",
                       "--check", "--require-current")
    marker = (library / ".melodee-volume").read_text(encoding="utf-8").strip()
    if marker != manifest["volumeMarker"]:
        raise RecoveryError("restored volume marker does not match the recovery point")
    row = deployment.psql("SELECT public_id::text || '|' || mount_path FROM storage_volume")
    counts = {
        "artists": deployment.psql("SELECT count(*) FROM artist"),
        "releases": deployment.psql("SELECT count(*) FROM release"),
        "tracks": deployment.psql("SELECT count(*) FROM track"),
        "accounts": deployment.psql("SELECT count(*) FROM account"),
        "listeningEvents": deployment.psql("SELECT count(*) FROM listening_event"),
    }
    if counts != manifest["rowCounts"]:
        raise RecoveryError(f"restored row counts differ from the recovery point: {counts}")
    out(f"PASS restored schema is current; Storage Volume row: {row}")
    out(f"PASS volume marker and row counts match the recovery point: {counts}")
    out("PASS restored stack is ready at the restored origin; source backup was read-only")
    out("The restored environment uses a new database password; existing account sessions remain "
        "valid because identity state and the API state volume were restored together.")


def restore_external(args: argparse.Namespace, source: Path, manifest: dict,
                     original: dict[str, str]) -> None:
    """Restore a recovery point into a separately provisioned external database.

    The target database must exist, be empty of Melodee schema and have a
    different name from the source. Melodee never creates, drops or alters an
    external database or role; it restores only the configured target and then
    grants the separately provisioned runtime role its least-privilege access.
    """
    target_database = args.target_database
    if not target_database:
        raise RecoveryError("external restore requires --target-database naming the "
                            "pre-provisioned, empty target database")
    admin_url = os.environ.get(args.target_admin_url_env, "")
    app_url = os.environ.get(args.target_app_url_env, "")
    if not admin_url or not app_url:
        raise RecoveryError(f"external restore requires {args.target_admin_url_env} and "
                            f"{args.target_app_url_env} in the environment; pass secrets by "
                            "environment, never command arguments")
    target = parse_target(admin_url)
    app_target = parse_target(app_url)
    if target["database"] != target_database or app_target["database"] != target_database:
        raise RecoveryError("the target URLs do not name --target-database; refusing an "
                            "ambiguous restore target")
    source_database = manifest.get("databaseName") or parse_target(
        original.get("MELODEE_DB_ADMIN_URL", "")).get("database")
    if not source_database:
        raise RecoveryError("the recovery point does not identify the source database")
    if target_database.casefold() == str(source_database).casefold():
        raise RecoveryError("the external restore target must have a different database name "
                            "from the source; create a new empty database for the restore")
    image = (args.target_client_image or manifest.get("clientImage")
             or original.get("MELODEE_DB_CLIENT_IMAGE")
             or original.get("MELODEE_POSTGRES_IMAGE") or "")
    require_client_image(image)
    values = dict(original)
    values.update({
        "MELODEE_DATABASE_MODE": "external",
        "MELODEE_DB_ADMIN_URL": admin_url,
        "MELODEE_DB_APP_URL": app_url,
        "MELODEE_DB_CLIENT_IMAGE": image,
    })
    source_major = int(manifest.get("schemaState", {}).get("serverMajor") or 0)
    target_major = int(client_scalar(values, image, admin_url,
                                    "SELECT current_setting('server_version_num')::int / 10000"))
    if source_major and target_major < source_major:
        raise RecoveryError(f"target PostgreSQL major {target_major} is older than the recovery "
                            f"point major {source_major}; restore into the same or a newer major")
    version = client_run(values, image, admin_url, ["pg_restore", "--version"], binary=False)
    match = re.search(r"(\d+)", (version.stdout or ""))
    if not match or int(match.group(1)) < source_major:
        raise RecoveryError("the configured pg_restore client is older than the recovery point "
                            "server major; configure MELODEE_DB_CLIENT_IMAGE with a matching client")
    occupied = client_scalar(
        values, image, admin_url,
        "SELECT coalesce((SELECT to_regclass('public.schema_migration')::text), '')")
    if occupied:
        raise RecoveryError("the target database already contains a Melodee schema; choose an "
                            "empty, pre-provisioned database")
    tables = int(client_scalar(
        values, image, admin_url,
        "SELECT count(*) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace "
        "WHERE n.nspname = 'public' AND c.relkind IN ('r','p','S','v','m','f')") or "0")
    if tables:
        raise RecoveryError("the target database is not empty; refusing to restore over existing "
                            "objects. Choose a new empty database.")
    destination = Path(args.dest_dir).resolve()
    if destination.exists() and any(destination.iterdir()):
        raise RecoveryError(f"restore destination is not empty: {destination}")
    if deployment_exists(args.project):
        raise RecoveryError(f"Compose project {args.project} already owns resources; choose a new project")
    destination.mkdir(parents=True, mode=0o700)
    destination.chmod(0o700)
    library = Path(args.library).resolve()
    inbound = Path(args.inbound).resolve()
    tls = Path(args.tls).resolve()
    for path in (library, inbound):
        path.mkdir(parents=True, mode=0o2770)
        path.chmod(0o2770)
    tls.mkdir(parents=True, mode=0o700)
    for name in ("fullchain.pem", "privkey.pem"):
        (tls / name).write_bytes((source / "configuration/tls" / name).read_bytes())
        (tls / name).chmod(0o600 if name == "privkey.pem" else 0o644)
    ca_dir = Path(args.target_ca_dir).resolve() if args.target_ca_dir else (destination / "db-ca")
    ca_dir.mkdir(parents=True, mode=0o700, exist_ok=True)
    captured_ca = source / "configuration/db-ca"
    if captured_ca.is_dir():
        for item in captured_ca.rglob("*"):
            if item.is_file():
                relative = item.relative_to(captured_ca)
                destination_file = ca_dir / relative
                destination_file.parent.mkdir(parents=True, exist_ok=True)
                destination_file.write_bytes(item.read_bytes())
                destination_file.chmod(0o600)
    for label, url in (("target admin", admin_url), ("target runtime", app_url)):
        sslrootcert = parse_target(url).get("sslrootcert")
        if sslrootcert:
            relative = sslrootcert.removeprefix("/etc/melodee-db/")
            if not (ca_dir / relative).is_file():
                raise RecoveryError(f"{label} sslrootcert is missing from the captured CA "
                                    "directory; place the certificate before restoring")
    if args.hostname and args.hostname != manifest.get("hostname"):
        raise RecoveryError("hostname change requires new TLS/WebAuthn qualification; restore the "
                            "same hostname or perform a separately documented origin migration")
    env = dict(original)
    env.update({
        "COMPOSE_PROJECT_NAME": args.project,
        "MELODEE_DATABASE_MODE": "external",
        "MELODEE_DB_ADMIN_URL": admin_url,
        "MELODEE_DB_APP_URL": app_url,
        "MELODEE_DB_CLIENT_IMAGE": image,
        "MELODEE_DB_TLS_CA_PATH": str(ca_dir),
        "MELODEE_LIBRARY_PATH": str(library),
        "MELODEE_INBOUND_PATH": str(inbound),
        "MELODEE_TLS_PATH": str(tls),
    })
    for item in args.set_env or []:
        key, sep, value = item.partition("=")
        if not sep or not key:
            raise RecoveryError("--set-env values must be KEY=VALUE")
        if key in {"MELODEE_DATABASE_MODE", "MELODEE_DB_ADMIN_URL",
                   "MELODEE_DB_APP_URL", "MELODEE_DB_CLIENT_IMAGE"}:
            raise RecoveryError(f"--set-env may not override restore database setting {key}")
        env[key] = value
    env_file = destination / "restore.env"
    write_private(env_file, "".join(f"{key}={value}\n" for key, value in env.items()))
    deployment = Deployment(
        compose_files=[Path(p) for p in args.compose], env_file=env_file, project=args.project,
        library=library, tls=tls, api_volume=args.api_volume or f"{args.project}_api-data",
        postgres_service=args.postgres_service, api_service=args.api_service,
        db_user=args.db_user, db_name=target_database, client_image=image,
    )
    step(f"Restoring into external target {database_target(admin_url)}")
    deployment.pg_restore((source / "database.dump").read_bytes(), url=admin_url)
    out("PASS database dump restored into the external target")
    app_role = parse_target(app_url)["user"]
    _grant_external_runtime(values, image, admin_url, target_database, app_role)
    out(f"PASS runtime role {app_role} granted least-privilege access on the target")
    subprocess.run(["docker", "run", "--rm", "-v", f"{deployment.api_volume}:/dst",
                    "-v", f"{source}:/src:ro", "alpine:3.22", "tar", "-C", "/dst",
                    "-xf", "/src/api-data.tar"], check=True, capture_output=True)
    with tarfile.open(source / "library.tar") as archive:
        archive.extractall(destination, filter="data")
    extracted = destination / "library"
    if extracted != library:
        if library.exists() and any(library.iterdir()):
            raise RecoveryError(f"library destination is not empty: {library}")
        for child in extracted.iterdir():
            child.rename(library / child.name)
        extracted.rmdir()
    for path in (library, inbound):
        path.chmod(0o2770)
    step("Starting the restored stack against the external database")
    deployment.compose("up", "-d")
    deployment.wait_ready()
    environment = deployment.env()
    environment["MELODEE_DATABASE_URL"] = admin_url
    deployment.compose("run", "--rm", "--no-deps", "-e", "MELODEE_DATABASE_URL",
                       deployment.api_service, "migrate", "--check", "--require-current",
                       env=environment)
    marker = (library / ".melodee-volume").read_text(encoding="utf-8").strip()
    if marker != manifest["volumeMarker"]:
        raise RecoveryError("restored volume marker does not match the recovery point")
    row = deployment.psql("SELECT public_id::text || '|' || mount_path FROM storage_volume")
    counts = {
        "artists": deployment.psql("SELECT count(*) FROM artist"),
        "releases": deployment.psql("SELECT count(*) FROM release"),
        "tracks": deployment.psql("SELECT count(*) FROM track"),
        "accounts": deployment.psql("SELECT count(*) FROM account"),
        "listeningEvents": deployment.psql("SELECT count(*) FROM listening_event"),
    }
    if counts != manifest["rowCounts"]:
        raise RecoveryError(f"restored row counts differ from the recovery point: {counts}")
    out(f"PASS restored schema is current; Storage Volume row: {row}")
    out(f"PASS volume marker and row counts match the recovery point: {counts}")
    out("PASS restored stack is ready against the external database; source backup was read-only")
    out("The external server, its roles and unrelated databases were not created, dropped or "
        "altered. Keep the owner's server-level backup/PITR process authoritative.")


def _grant_external_runtime(values: dict[str, str], image: str, admin_url: str,
                            database: str, role: str) -> None:
    """Apply the documented runtime grants inside the restored target only."""
    quoted_role = '"' + role.replace('"', '""') + '"'
    quoted_database = '"' + database.replace('"', '""') + '"'
    sql = (
        f"GRANT CONNECT, TEMPORARY ON DATABASE {quoted_database} TO {quoted_role};\n"
        f"GRANT USAGE ON SCHEMA public TO {quoted_role};\n"
        f"GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO {quoted_role};\n"
        f"GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO {quoted_role};\n"
        f"GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA public TO {quoted_role};\n"
        f"ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT SELECT, INSERT, UPDATE, DELETE "
        f"ON TABLES TO {quoted_role};\n"
        f"ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT USAGE, SELECT ON SEQUENCES "
        f"TO {quoted_role};\n"
        f"ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT EXECUTE ON FUNCTIONS TO {quoted_role};"
    )
    client_run(values, image, admin_url, ["psql", "-v", "ON_ERROR_STOP=1", "-c", sql])


def deployment_exists(project: str) -> bool:
    """Any Compose resource (container, volume or network) already owns this project."""
    label = f"label=com.docker.compose.project={project}"
    for command in (["docker", "ps", "-a", "--filter", label, "--format", "{{.ID}}"],
                    ["docker", "volume", "ls", "--filter", label, "--format", "{{.Name}}"],
                    ["docker", "network", "ls", "--filter", label, "--format", "{{.ID}}"]):
        result = subprocess.run(command, capture_output=True, text=True, check=False)
        if result.returncode == 0 and result.stdout.strip():
            return True
    return False


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="action", required=True)
    common = {
        "--compose": dict(action="append", default=[], help="Compose file (repeatable)"),
        "--env-file": dict(default=".env"),
        "--project": dict(required=True),
        "--library": dict(required=True),
        "--tls": dict(required=True),
        "--api-volume": dict(default=None),
        "--postgres-service": dict(default="postgres"),
        "--api-service": dict(default="api"),
        "--db-user": dict(default="melodee"),
        "--db-name": dict(default="melodee"),
    }
    backup_parser = sub.add_parser("backup")
    backup_parser.add_argument("--dest", required=True)
    for name, options in common.items():
        backup_parser.add_argument(name, **options)
    verify_parser = sub.add_parser("verify")
    verify_parser.add_argument("--backup", required=True)
    restore_parser = sub.add_parser("restore")
    restore_parser.add_argument("--backup", required=True)
    restore_parser.add_argument("--dest-dir", required=True)
    restore_parser.add_argument("--hostname", default=None)
    restore_parser.add_argument("--set-env", action="append", default=[])
    for name, options in common.items():
        if name == "--library":
            restore_parser.add_argument(name, **options)
        elif name == "--tls":
            restore_parser.add_argument(name, **options)
        else:
            restore_parser.add_argument(name, **options)
    restore_parser.add_argument("--inbound", required=True)
    restore_parser.add_argument("--target-database", default=None,
                                help="external mode: pre-provisioned empty target database name")
    restore_parser.add_argument("--target-admin-url-env", default="MELODEE_RESTORE_ADMIN_DATABASE_URL",
                                help="environment variable holding the target admin URL")
    restore_parser.add_argument("--target-app-url-env", default="MELODEE_RESTORE_APP_DATABASE_URL",
                                help="environment variable holding the target runtime URL")
    restore_parser.add_argument("--target-client-image", default=None,
                                help="immutable PostgreSQL client image for the target major")
    restore_parser.add_argument("--target-ca-dir", default=None,
                                help="host directory for the target PostgreSQL CA certificate")
    args = parser.parse_args(argv)

    def add_compose_default(namespace):
        if not namespace.compose:
            namespace.compose = [str(ROOT / "compose.yaml")]

    try:
        if args.action in {"backup", "restore"}:
            add_compose_default(args)
        if args.action == "backup":
            backup(args)
        elif args.action == "verify":
            verify(args)
        elif args.action == "restore":
            restore(args)
    except RecoveryError as error:
        print(f"ERROR: {error}", file=sys.stderr)
        return 1
    except subprocess.CalledProcessError as error:
        print(f"ERROR: command failed ({error.returncode})", file=sys.stderr)
        return 1
    except (OSError, ValueError, KeyError) as error:
        print(f"ERROR: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
