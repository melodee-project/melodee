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

The commands are intentionally explicit about host paths and project names; they
do not guess or reuse an existing installation.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import os
import secrets
import stat
import subprocess
import sys
import tarfile
import time
from pathlib import Path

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


class Deployment:
    """A Compose deployment addressed by explicit files, project and paths."""

    def __init__(self, *, compose_files: list[Path], env_file: Path, project: str,
                 library: Path, tls: Path, api_volume: str | None = None,
                 postgres_service: str = "postgres", api_service: str = "api",
                 db_user: str = "melodee", db_name: str = "melodee"):
        self.compose_files = compose_files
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

    @property
    def hostname(self) -> str:
        return self.values.get("MELODEE_HOSTNAME") or self.values.get("MELODEE_DEV_HOSTNAME", "")

    def env(self) -> dict[str, str]:
        return {**os.environ, **self.values}

    def compose(self, *args: str, check: bool = True, binary: bool = False,
                input_bytes: bytes | None = None) -> subprocess.CompletedProcess:
        command = ["docker", "compose"]
        for path in self.compose_files:
            command += ["-f", str(path)]
        command += ["--env-file", str(self.env_file), "-p", self.project, *args]
        result = subprocess.run(command, cwd=str(ROOT), capture_output=True, check=False,
                                input=input_bytes, text=not binary, env=self.env())
        if check and result.returncode != 0:
            detail = result.stderr if isinstance(result.stderr, str) else \
                result.stderr.decode("utf-8", "replace")
            raise RecoveryError(f"compose {' '.join(args)} failed: "
                                f"{(detail or '').strip().splitlines()[-1] if detail else 'no output'}")
        return result

    def psql(self, sql: str, *, check: bool = True) -> str:
        result = self.compose("exec", "-T", self.postgres_service, "psql", "-U", self.db_user,
                              "-d", self.db_name, "-tAc", sql, check=check)
        return (result.stdout or "").strip()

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
    dump = target / "database.dump"
    result = deployment.compose("exec", "-T", deployment.postgres_service, "pg_dump",
                                "-U", deployment.db_user, "-d", deployment.db_name, "-Fc",
                                binary=True)
    if result.returncode != 0 or not result.stdout:
        detail = result.stderr.decode("utf-8", "replace").strip().splitlines()
        raise RecoveryError(f"pg_dump failed: {detail[-1] if detail else 'no output'}")
    dump.write_bytes(result.stdout)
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
        "schemaState": {
            "applied": deployment.psql("SELECT count(*) FROM schema_migration"),
            "maxVersion": deployment.psql("SELECT max(version) FROM schema_migration"),
            "serverVersion": deployment.psql("SHOW server_version"),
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
    original = dict(line.split("=", 1) for line in
                    (source / "configuration/env").read_text(encoding="utf-8").splitlines()
                    if "=" in line and not line.startswith("#"))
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


def deployment_exists(project: str) -> bool:
    result = subprocess.run(["docker", "volume", "ls", "--filter",
                             f"label=com.docker.compose.project={project}", "--format", "{{.Name}}"],
                            capture_output=True, text=True, check=False)
    return bool([line for line in result.stdout.splitlines() if line])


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
