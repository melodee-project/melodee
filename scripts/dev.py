#!/usr/bin/env python3
"""Local development launcher for the Melodee consolidated repository.

Builds first-party images from this repository's component directories
(api/, admin-ui/, auth-ui/, cli/), runs the real stack behind a loopback-only
HTTPS edge, and provides bootstrap/verification helpers. Persistent state is
never deleted implicitly.

Run `./scripts/dev --help` for the command list.
"""

from __future__ import annotations

import argparse
import json
import os
import secrets
import shutil
import socket
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import provenance  # noqa: E402  (repository-local build provenance helper)

ROOT = Path(__file__).resolve().parent.parent
DEV = ROOT / "dev"
ENV_FILE = Path(os.environ.get("MELODEE_DEV_ENV_FILE") or DEV / "dev.env")
COMPOSE_FILE = ROOT / "compose.dev.yaml"


def read_env() -> dict[str, str]:
    values: dict[str, str] = {}
    if not ENV_FILE.exists():
        return values
    for line in ENV_FILE.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        key, value = line.split("=", 1)
        values[key.strip()] = value.strip()
    return values


# The private dev.env is the durable source for the project namespace and
# loopback ports. A command-line environment value still wins for one-off
# overrides, but a plain `./scripts/dev status` must probe the ports the stack
# actually uses (previously it fell back to 8443/8025 and reported a healthy
# stack as unreachable).
_SETTINGS = read_env()
# A dedicated development namespace and non-conflicting ports can be selected
# without touching an existing installation:
#   MELODEE_DEV_PROJECT=melodee-baseline MELODEE_DEV_EDGE_PORT=9443 \
#   MELODEE_DEV_MAILPIT_PORT=9025 ./scripts/dev up
PROJECT = (
    os.environ.get("MELODEE_DEV_PROJECT")
    or _SETTINGS.get("COMPOSE_PROJECT_NAME")
    or "melodee-dev"
)
IMAGE_PREFIX = (
    os.environ.get("MELODEE_DEV_IMAGE_PREFIX")
    or _SETTINGS.get("MELODEE_DEV_IMAGE_PREFIX")
    or PROJECT
)
DEFAULT_HOST = "melodee.localhost"
EDGE_PORT = int(
    os.environ.get("MELODEE_DEV_EDGE_PORT")
    or _SETTINGS.get("MELODEE_DEV_EDGE_PORT")
    or 8443
)
MAILPIT_PORT = int(
    os.environ.get("MELODEE_DEV_MAILPIT_PORT")
    or _SETTINGS.get("MELODEE_DEV_MAILPIT_PORT")
    or 8025
)
# Component source locations inside this repository. The environment overrides
# stay for a renamed checkout directory; no source lives outside this repository.
COMPONENTS = {
    "api": Path(os.environ.get("MELODEE_API_SRC") or _SETTINGS.get("MELODEE_API_SRC") or ROOT / "api"),
    "admin-ui": Path(
        os.environ.get("MELODEE_ADMIN_UI_SRC")
        or _SETTINGS.get("MELODEE_ADMIN_UI_SRC")
        or ROOT / "admin-ui"
    ),
    "auth-ui": Path(
        os.environ.get("MELODEE_AUTH_UI_SRC")
        or _SETTINGS.get("MELODEE_AUTH_UI_SRC")
        or ROOT / "auth-ui"
    ),
    "cli": Path(os.environ.get("MELODEE_CLI_SRC") or _SETTINGS.get("MELODEE_CLI_SRC") or ROOT / "cli"),
}
SERVICES = {
    "api": "api",
    "admin-ui": "admin-ui",
    "auth-ui": "auth-ui",
    "cli": "cli",
}
def component_version(name: str) -> str:
    """The component's own VERSION file is the single version authority."""
    return (COMPONENTS[name] / "VERSION").read_text(encoding="utf-8").strip()


COMPONENT_VERSIONS = {name: component_version(name) for name in COMPONENTS}


def out(message: str = "") -> None:
    print(message, flush=True)


def step(message: str) -> None:
    print(f"\n==> {message}", flush=True)


def fail(message: str, hint: str | None = None) -> "NoReturn":  # noqa: F821
    print(f"ERROR: {message}", file=sys.stderr, flush=True)
    if hint:
        print(f"       {hint}", file=sys.stderr, flush=True)
    raise SystemExit(1)


def run(
    command: list[str],
    *,
    check: bool = True,
    capture: bool = False,
    cwd: Path | None = None,
    env: dict[str, str] | None = None,
) -> subprocess.CompletedProcess[str]:
    try:
        return subprocess.run(
            command,
            check=check,
            capture_output=capture,
            text=True,
            cwd=str(cwd or ROOT),
            env=env,
        )
    except FileNotFoundError:
        fail(f"required command not found: {command[0]}")
    except subprocess.CalledProcessError as error:
        if capture and error.stderr:
            print(error.stderr.strip(), file=sys.stderr)
        fail(f"command failed ({error.returncode}): {' '.join(command)}")


def compose(*args: str, capture: bool = False, check: bool = True,
            env: dict[str, str] | None = None) -> subprocess.CompletedProcess[str]:
    # Ambient shell credentials (e.g., from another Melodee instance) must not
    # override dev.env via Docker Compose's process-environment precedence.
    child_env = dict(os.environ if env is None else env)
    if ENV_FILE.exists():
        dev_values = read_env()
        for key in ("MELODEE_DB_PASSWORD", "MELODEE_APP_DB_PASSWORD"):
            if key in dev_values:
                child_env[key] = dev_values[key]
    return run(
        [
            "docker",
            "compose",
            "-f",
            str(COMPOSE_FILE),
            "--env-file",
            str(ENV_FILE),
            "-p",
            PROJECT,
            *args,
        ],
        capture=capture,
        check=check,
        env=child_env,
    )


def image_tag(component: str) -> str:
    return f"{IMAGE_PREFIX}/{component}:local"


def write_private(path: Path, content: str, mode: int = 0o600) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, mode)
    with os.fdopen(fd, "w", encoding="utf-8") as handle:
        handle.write(content)
    path.chmod(mode)


def port_free(port: int) -> bool:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        try:
            sock.bind(("127.0.0.1", port))
        except OSError:
            return False
    return True


def running_services() -> set[str]:
    if not ENV_FILE.exists():
        return set()
    # Include restarting project containers because they still hold published
    # host ports while failing to start and must not trip require_ports().
    result = compose(
        "ps", "--status", "running", "--status", "restarting", "--services",
        capture=True, check=False,
    )
    return {line.strip() for line in result.stdout.splitlines() if line.strip()}


def require_ports() -> None:
    # Ports held by this project's own containers are expected on a restart.
    running = running_services()
    for port, what, service in ((EDGE_PORT, "HTTPS edge", "proxy"), (MAILPIT_PORT, "Mailpit UI", "mailpit")):
        if service in running:
            continue
        if not port_free(port):
            fail(
                f"TCP port {port} on 127.0.0.1 is already in use ({what})",
                "stop the other process or set a different port before starting the dev stack",
            )


def doctor() -> None:
    step("Host prerequisites")
    missing = [tool for tool in ("docker", "openssl", "curl") if shutil.which(tool) is None]
    if missing:
        fail(f"missing required tools: {', '.join(missing)}")
    run(["docker", "compose", "version"], capture=True)
    info = run(["docker", "info", "--format", "{{.ServerVersion}}"], capture=True, check=False)
    if info.returncode != 0:
        fail("the Docker daemon is not reachable for this user")
    out(f"docker {info.stdout.strip()} ({os.uname().machine})")
    for name, path in COMPONENTS.items():
        if not (path / "Dockerfile").is_file():
            fail(f"component source missing: {path}", "run this from a complete melodee checkout")
        out(f"{name:9} {path.relative_to(ROOT)} @ {COMPONENT_VERSIONS[name]}")
    if shutil.which("certutil") is None:
        out("note: certutil is unavailable; browser trust of the development CA must be installed manually")
    require_ports()
    if {"proxy", "mailpit"} & running_services():
        out(f"ports {EDGE_PORT} and {MAILPIT_PORT} are held by this project's containers")
    else:
        out(f"ports {EDGE_PORT} and {MAILPIT_PORT} are free")


def configure(force: bool = False) -> None:
    doctor()
    step("Development configuration")
    for directory in (
        DEV / "data",
        DEV / "data/library",
        DEV / "data/library/inbound",
        DEV / "data/library/inbound/incoming",
        DEV / "data/library/objects",
        DEV / "data/library/.staging",
        DEV / "secrets",
        DEV / "secrets/tls",
        DEV / "secrets/ca",
        DEV / "cli-work",
        DEV / "fixtures",
    ):
        directory.mkdir(parents=True, exist_ok=True)
        if directory.name != "secrets" and "secrets" not in directory.parts:
            directory.chmod(0o2775)

    if ENV_FILE.exists() and not force:
        out(f"keeping existing {ENV_FILE.relative_to(ROOT)} (private credentials)")
    else:
        uid = os.getuid()
        gid = os.getgid()
        password = secrets.token_hex(32)
        values = {
            "COMPOSE_PROJECT_NAME": PROJECT,
            "MELODEE_DEV_IMAGE_PREFIX": IMAGE_PREFIX,
            "MELODEE_DEV_EDGE_PORT": str(EDGE_PORT),
            "MELODEE_DEV_MAILPIT_PORT": str(MAILPIT_PORT),
            "MELODEE_DEV_HOSTNAME": DEFAULT_HOST,
            "MELODEE_DEV_UID": str(uid),
            "MELODEE_DEV_GID": str(gid),
            "MELODEE_DB_PASSWORD": password,
            "MELODEE_APP_DB_PASSWORD": secrets.token_hex(32),
            "MELODEE_API_SRC": str(COMPONENTS["api"].resolve()),
            "MELODEE_ADMIN_UI_SRC": str(COMPONENTS["admin-ui"].resolve()),
            "MELODEE_AUTH_UI_SRC": str(COMPONENTS["auth-ui"].resolve()),
            "MELODEE_CLI_SRC": str(COMPONENTS["cli"].resolve()),
        }
        write_private(ENV_FILE, "".join(f"{key}={value}\n" for key, value in values.items()))
        out(f"wrote {ENV_FILE.relative_to(ROOT)} (mode 0600)")
        # The library must be writable by the container user through the shared group.
        for path in (DEV / "data/library", DEV / "data/library/inbound", DEV / "data/library/objects", DEV / "data/library/.staging", DEV / "cli-work"):
            path.chmod(0o2775)

    generate_tls()
    trust_ca()


def generate_tls() -> None:
    ca_dir = DEV / "secrets/ca"
    tls_dir = DEV / "secrets/tls"
    ca_key, ca_crt = ca_dir / "dev-ca.key", ca_dir / "dev-ca.crt"
    server_key, server_csr, server_crt = tls_dir / "server.key", tls_dir / "server.csr", tls_dir / "server.crt"
    chain = tls_dir / "fullchain.pem"
    if chain.exists() and server_key.exists() and ca_crt.exists():
        out("TLS material present; keeping the existing development CA")
        return
    step("Development CA and server certificate")
    host = read_env().get("MELODEE_DEV_HOSTNAME", DEFAULT_HOST)
    run([
        "openssl", "req", "-x509", "-newkey", "rsa:3072", "-nodes", "-sha256", "-days", "825",
        "-subj", "/CN=Melodee Development CA", "-keyout", str(ca_key), "-out", str(ca_crt),
    ], capture=True)
    run([
        "openssl", "req", "-newkey", "rsa:2048", "-nodes", "-sha256",
        "-subj", f"/CN={host}", "-keyout", str(server_key), "-out", str(server_csr),
    ], capture=True)
    ext = tls_dir / "server.ext"
    ext.write_text(
        "basicConstraints=CA:FALSE\n"
        "keyUsage=digitalSignature,keyEncipherment\n"
        "extendedKeyUsage=serverAuth\n"
        f"subjectAltName=DNS:{host},DNS:localhost,IP:127.0.0.1\n",
        encoding="utf-8",
    )
    run([
        "openssl", "x509", "-req", "-in", str(server_csr), "-CA", str(ca_crt), "-CAkey", str(ca_key),
        "-CAcreateserial", "-days", "397", "-sha256", "-extfile", str(ext), "-out", str(server_crt),
    ], capture=True)
    chain.write_text(
        server_crt.read_text(encoding="utf-8") + ca_crt.read_text(encoding="utf-8"),
        encoding="utf-8",
    )
    ca_key.chmod(0o600)
    server_key.chmod(0o600)
    # The chain and key are mounted into nginx (read-only) and must be readable
    # by the nginx worker user inside the container.
    for path in (chain, server_crt, ca_crt):
        path.chmod(0o644)
    out(f"issued {host} (SANs {host}, localhost, 127.0.0.1) from a private CA")


def trust_ca() -> None:
    ca_crt = DEV / "secrets/ca/dev-ca.crt"
    if shutil.which("certutil") is None or not ca_crt.exists():
        return
    home = Path.home()
    nssdb = home / ".pki/nssdb"
    nssdb.mkdir(parents=True, exist_ok=True)
    run(["certutil", "-d", f"sql:{nssdb}", "-D", "-n", "Melodee Development CA"], check=False, capture=True)
    run(["certutil", "-d", f"sql:{nssdb}", "-A", "-t", "C,,", "-n", "Melodee Development CA", "-i", str(ca_crt)], capture=True)
    out("installed the development CA in the browser NSS store (~/.pki/nssdb)")


def pinned_services() -> list[str]:
    """Third-party images pinned by digest in the development topology."""
    import re

    text = COMPOSE_FILE.read_text(encoding="utf-8")
    return sorted(set(re.findall(r"image:\s+([^\s]+@sha256:[a-f0-9]{64})", text)))


def read_manifest() -> dict | None:
    path = DEV / "build-manifest.json"
    if not path.exists():
        return None
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return None


def stale_components() -> tuple[list[str], list[str]]:
    """Split present images into (content-stale, revision-only-drift).

    Content staleness compares the component source tree hash and is what
    decides a rebuild. Revision-only drift means the image content matches
    the current sources but was labelled from an older git revision; a
    rebuild would produce identical image content, so it is informational.
    A missing, unreadable or pre-per-component manifest, or a missing
    entry for a component, means unknown provenance: treat as stale.
    """
    recorded = read_manifest()
    if recorded is None:
        return sorted(SERVICES), []
    components = recorded.get("components")
    if not components:
        # Older manifests recorded a single revision for every component.
        return sorted(SERVICES), []
    stale: list[str] = []
    revision_drift: list[str] = []
    for component in sorted(SERVICES):
        entry = components.get(component)
        if entry is None:
            stale.append(component)
            continue
        source = entry.get("source") or {}
        current_component = provenance.source_identity(component)
        if source.get("sha256") != current_component["sha256"]:
            stale.append(component)
        elif source.get("revision") != current_component["revision"]:
            revision_drift.append(component)
    return stale, revision_drift


def warn_if_manifest_is_stale() -> None:
    """Never let present-but-old images look like the current source contents."""
    manifest = read_manifest()
    if manifest is None:
        out("WARNING: no development build manifest; rebuild before trusting the running image identity.")
        return
    components = manifest.get("components")
    if not components:
        out("")
        out("WARNING: the development build manifest predates per-component provenance; "
            "rebuild before trusting the running image identity.")
        out("")
        return
    stale, revision_drift = stale_components()
    if stale:
        out("")
        out("WARNING: these development images were built from different source contents:")
        for component in stale:
            recorded_sha = (components.get(component) or {}).get("source", {}).get("sha256")
            current_sha = provenance.source_identity(component)["sha256"]
            out(f"         {component:9} recorded {recorded_sha}  current {current_sha}")
        out("         Rebuild each affected component with `./scripts/dev rebuild <component>`.")
        out("")
    if revision_drift:
        out("")
        out(f"NOTE: images for {', '.join(revision_drift)} were labelled from an earlier git revision; "
            "their recorded source contents match the current tree, so no rebuild is required.")
        out("")


def existing_images() -> set[str]:
    tags = {service: f"{IMAGE_PREFIX}/{service}:local" for service in ("api", "admin-ui", "auth-ui", "cli")}
    present = set()
    for service, tag in tags.items():
        result = run(["docker", "image", "inspect", tag], capture=True, check=False)
        if result.returncode == 0:
            present.add(service)
    return present


def build(components: list[str] | None = None) -> None:
    step("Building first-party images from repository-local component sources")
    targets = components or list(SERVICES)
    # Preserve manifest entries for components not being (re)built now.
    entries = dict((read_manifest() or {}).get("components") or {})
    entries = {component: entry for component, entry in entries.items() if component in SERVICES}
    for component in targets:
        entries.pop(component, None)
    for component in targets:
        identity = provenance.source_identity(component)
        if identity["dirty"]:
            out(f"NOTE: development build of {component} from {identity['state']} sources; "
                f"recording dirty=true, {identity['dirtyFileCount']} changed path(s), "
                f"source {identity['sha256']}")
        env = os.environ.copy()
        env.update(
            MELODEE_SOURCE_REVISION=identity["revision"],
            MELODEE_SOURCE_DIRTY="true" if identity["dirty"] else "false",
            MELODEE_SOURCE_SHA256=identity["sha256"],
        )
        compose("build", SERVICES[component], env=env)
        after = provenance.source_identity(component)
        changed = after["sha256"] != identity["sha256"]
        if changed:
            out(f"WARNING: {component} sources changed during the build; recording the "
                f"build-time identity {identity['sha256']} (current {after['sha256']}).")
        try:
            entry = provenance.build_manifest(component, image_tag(component), identity=identity)
        except provenance.ProvenanceError as error:
            fail(f"{component}: {error}", "the image was built but its provenance could not be verified")
        entry["source"]["changedDuringBuild"] = changed
        if changed:
            entry["source"]["sha256AfterBuild"] = after["sha256"]
        entries[component] = entry
    manifest = {
        "schema": "melodee-dev-build-manifest/3",
        "generatedAt": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "project": PROJECT,
        "mode": "development",
        "sources": {component: entry["source"] for component, entry in entries.items()},
        "components": entries,
        "pinnedServices": pinned_services(),
    }
    DEV.mkdir(parents=True, exist_ok=True)
    (DEV / "build-manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    out(f"recorded exact source content identity and image labels in "
        f"{(DEV / 'build-manifest.json').relative_to(ROOT)}")
    if any(entry["source"]["dirty"] for entry in entries.values()):
        out("development image is explicitly marked dirty; candidate builds reject these inputs")


def migrate() -> None:
    step("Applying database migrations")
    compose("run", "--rm", "migrate", capture=False)


def admin_database_url() -> str:
    values = read_env()
    return f"postgres://melodee:{values['MELODEE_DB_PASSWORD']}@postgres:5432/melodee"


def register_volume() -> None:
    step("Registering the development Storage Volume")
    result = compose(
        "run", "--rm", "-e", f"MELODEE_DATABASE_URL={admin_database_url()}",
        "api", "storage", "init",
        "--name", "Development library",
        "--kind", "local",
        "--mount", "/media/library",
        capture=True,
    )
    out(result.stdout.strip())


def wait_for(url: str, *, timeout: int = 120, expect: int = 200) -> None:
    ca = DEV / "secrets/ca/dev-ca.crt"
    host = read_env().get("MELODEE_DEV_HOSTNAME", DEFAULT_HOST)
    deadline = time.time() + timeout
    while time.time() < deadline:
        result = run([
            "curl", "-sS", "-o", "/dev/null", "-w", "%{http_code}",
            "--resolve", f"{host}:{EDGE_PORT}:127.0.0.1", "--cacert", str(ca), url,
        ], capture=True, check=False)
        if result.returncode == 0 and result.stdout.strip() == str(expect):
            return
        time.sleep(3)
    fail(f"{url} did not return HTTP {expect} within {timeout}s", "inspect `./scripts/dev logs api`")


def ensure_app_credential() -> None:
    """Make the developer stack use the same restricted role as the composed product.

    An existing dev.env (or database) predates credential separation. Add an
    independent application secret and, when PostgreSQL is already running,
    create/update the role without deleting data or printing either secret.
    """
    values = read_env()
    if not values:
        return
    password = values.get("MELODEE_APP_DB_PASSWORD")
    if not password:
        password = secrets.token_hex(32)
        values["MELODEE_APP_DB_PASSWORD"] = password
        write_private(ENV_FILE, "".join(f"{key}={value}\n" for key, value in values.items()))
        out("added an independent application database credential to dev.env")
    running = compose("ps", "--status", "running", "--services", capture=True,
                      check=False).stdout
    if "postgres" not in running.split():
        return
    sql = f"""
DO $$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'melodee_app') THEN
    CREATE ROLE melodee_app LOGIN;
  END IF;
END
$$;
ALTER ROLE melodee_app WITH LOGIN PASSWORD '{password}'
  NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
REVOKE ALL ON DATABASE melodee FROM melodee_app;
GRANT CONNECT, TEMPORARY ON DATABASE melodee TO melodee_app;
GRANT USAGE ON SCHEMA public TO melodee_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO melodee_app;
GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO melodee_app;
GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA public TO melodee_app;
ALTER DEFAULT PRIVILEGES IN SCHEMA public
  GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO melodee_app;
ALTER DEFAULT PRIVILEGES IN SCHEMA public
  GRANT USAGE, SELECT ON SEQUENCES TO melodee_app;
ALTER DEFAULT PRIVILEGES IN SCHEMA public
  GRANT EXECUTE ON FUNCTIONS TO melodee_app;
"""
    compose("exec", "-T", "postgres", "psql", "-U", "melodee", "-d", "melodee",
            "-v", "ON_ERROR_STOP=1", "-c", sql, capture=True)


def _grant_group_write(root: Path) -> None:
    """Give the storage group write access to dropped release trees.

    The API runs as the storage group. A release copied into the drop usually
    keeps its source modes (0755 directories), but consuming it needs write
    access to the release directory tree: a cross-directory rename updates the
    moved directory's ``..`` entry, and deletion unlinks entries inside it. The
    dev launcher owns this disposable tree, so it repairs the mode on every
    launch. A default ACL on the drop root lets ordinary later copies inherit
    that group write.
    """
    for current, directories, files in os.walk(root):
        base = Path(current)
        for path in (base, *(base / name for name in files)):
            if path.is_symlink():
                continue
            try:
                mode = path.stat().st_mode & 0o7777
                path.chmod(mode | (0o070 if path.is_dir() else 0o060))
            except OSError:
                continue
        directories[:] = [name for name in directories if not (base / name).is_symlink()]
    if shutil.which("setfacl") is not None:
        subprocess.run(
            ["setfacl", "-d", "-m", "g::rwx", str(root)],
            check=False,
            capture_output=True,
        )


def ensure_drop_directory() -> None:
    """Keep the auto-ingest drop directory usable by the operator.

    The API watcher creates inbound/incoming when missing, owned by the
    container user; if that happens first, the host user cannot drop releases
    into it. The dev launcher owns this disposable tree, so it pre-creates the
    folder, repairs a drop box the operator can still take back ownership of,
    and grants the storage group write access to already-dropped release
    trees so the watcher can consume them. A directory owned by someone else
    gets an exact repair command.
    """
    drop = DEV / "data/library/inbound/incoming"
    drop.mkdir(parents=True, exist_ok=True)
    if not os.access(drop, os.W_OK):
        fail(
            f"{drop} is not writable by uid {os.getuid()} "
            "(the API container probably created it before the launcher did)",
            f"repair it once with: sudo chown {os.getuid()}:{os.getgid()} {drop}",
        )
    drop.chmod(0o2775)
    _grant_group_write(drop)


def up(no_build: bool = False) -> None:
    require_ports()
    if not ENV_FILE.exists():
        configure()
    ensure_app_credential()
    ensure_drop_directory()
    if not no_build:
        present = existing_images()
        missing = [component for component in SERVICES if component not in present]
        stale, revision_drift = stale_components()
        rebuilds = [component for component in stale if component not in missing]
        if missing:
            out(f"building missing images: {', '.join(missing)}")
        if rebuilds:
            out(f"rebuilding images whose source contents changed since they were built: "
                f"{', '.join(rebuilds)}")
        to_build = missing + rebuilds
        if to_build:
            build(to_build)
        else:
            out("all first-party images are present and match current source contents")
        if revision_drift:
            out(f"NOTE: images for {', '.join(revision_drift)} were labelled from an earlier git revision; "
                "their recorded source contents match the current tree, so they are reused as-is")
    migrate()
    register_volume()
    step("Starting services")
    compose("up", "-d", "postgres", "mailpit", "api", "auth-ui", "admin-ui", "proxy")
    wait_for(f"https://{read_env().get('MELODEE_DEV_HOSTNAME', DEFAULT_HOST)}:{EDGE_PORT}/healthz")
    wait_for(f"https://{read_env().get('MELODEE_DEV_HOSTNAME', DEFAULT_HOST)}:{EDGE_PORT}/readyz", timeout=180)
    out_status()
    out("")
    out("Next steps:")
    out("  1. ./scripts/dev bootstrap --name 'Administrator'   (creates the first account)")
    out("  2. open the printed URL in a browser and complete the bootstrap challenge")
    out("  3. enroll a passkey at /auth/account/passkeys")
    out("  4. ./scripts/dev fixtures                    (synthetic library)")
    out("  5. ./scripts/dev verify")


def out_status() -> None:
    host = read_env().get("MELODEE_DEV_HOSTNAME", DEFAULT_HOST)
    out("")
    out(f"Admin UI    https://{host}:{EDGE_PORT}/admin/")
    out(f"Auth UI     https://{host}:{EDGE_PORT}/auth/login")
    out(f"API         https://{host}:{EDGE_PORT}/api/v1/openapi.json")
    out(f"Mailpit     http://127.0.0.1:{MAILPIT_PORT}")
    out(f"CA bundle   {DEV.relative_to(ROOT)}/secrets/ca/dev-ca.crt")


def status() -> None:
    compose("ps")
    warn_if_manifest_is_stale()
    host = read_env().get("MELODEE_DEV_HOSTNAME", DEFAULT_HOST)
    ca = DEV / "secrets/ca/dev-ca.crt"
    if not ca.exists():
        out("not configured yet: run ./scripts/dev up")
        return
    for path in ("healthz", "readyz"):
        result = run([
            "curl", "-sS", "--resolve", f"{host}:{EDGE_PORT}:127.0.0.1", "--cacert", str(ca),
            f"https://{host}:{EDGE_PORT}/{path}",
        ], capture=True, check=False)
        out(f"{path}: {result.stdout.strip() if result.returncode == 0 else 'unreachable'}")
    out_status()


def logs(service: str | None) -> None:
    args = ["logs", "-f", "--tail=200"]
    if service:
        args.append(service)
    compose(*args)


def rebuild(component: str) -> None:
    if component not in SERVICES:
        fail(f"unknown component {component!r}", "choose api, admin-ui, auth-ui or cli")
    build([component])
    if component != "cli":
        compose("up", "-d", "--no-deps", SERVICES[component])
    out(f"rebuilt {component}")


def stop() -> None:
    compose("stop")
    out("stopped; data and volumes are preserved")


def start() -> None:
    ensure_app_credential()
    compose("start")
    status()


def bootstrap(name: str, reset: bool = False) -> None:
    step("Creating the first administrator and one-time challenge")
    args = ["run", "--rm", "-e", f"MELODEE_DATABASE_URL={admin_database_url()}",
            "api", "bootstrap", "--name", name]
    if reset:
        args.append("--reset")
    compose(*args)
    out("")
    out("Complete the challenge in the Auth UI at /auth/bootstrap with the code above.")
    out("The code is shown once and is never stored in this workspace.")


def fixtures() -> None:
    step("Generating synthetic music fixtures")
    script = ROOT / "scripts/dev_fixtures.py"
    run([sys.executable, str(script), "--out", str(DEV / "data/library/inbound/fixtures")])


def reset(yes: bool) -> None:
    if not yes:
        fail("reset is destructive", "re-run as ./scripts/dev reset --yes to delete the development database, library and CLI state")
    compose("down", "--remove-orphans")
    run(["docker", "volume", "rm", "-f", f"{PROJECT}-postgres", f"{PROJECT}-api"], check=False, capture=True)
    # Container-owned objects cannot be removed by the host user; delete them
    # inside the owned API image as root. This only ever touches ./dev.
    if (DEV / "data").exists() or (DEV / "cli-work").exists():
        run([
            "docker", "run", "--rm", "-u", "0", "-v", f"{DEV}:/dev",
            "--entrypoint", "sh", f"{IMAGE_PREFIX}/api:local", "-c", "rm -rf /dev/data /dev/cli-work",
        ], check=False, capture=True)
    for path in (DEV / "data", DEV / "cli-work"):
        if path.exists():
            shutil.rmtree(path, ignore_errors=True)
    out("removed the development database volumes, library data and CLI state")
    out("TLS material and credentials were kept; delete dev/secrets and dev/dev.env to rotate them")


def cli_command(args: list[str]) -> None:
    # --profile is a global Compose flag and must precede the `run`
    # subcommand; `compose run --profile ...` fails with "unknown flag".
    # Like the production `./melodee` launcher (system.py cli), inject the
    # TLS-validated dev origin so the documented `./scripts/dev cli <args>`
    # works against the dev stack without every caller repeating --server.
    if "--server" not in args:
        host = read_env().get("MELODEE_DEV_HOSTNAME", DEFAULT_HOST)
        args = ["--server", f"https://{host}:{EDGE_PORT}", *args]
    compose("--profile", "tools", "run", "--rm", "cli", *args)


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(
        prog="./scripts/dev",
        description="Local development stack for the Melodee Rust ecosystem",
    )
    sub = parser.add_subparsers(dest="command", required=True)

    sub.add_parser("doctor", help="check host prerequisites and component sources")
    sub.add_parser("configure", help="generate private credentials, CA and TLS material")
    up_parser = sub.add_parser("up", help="rebuild outdated images, migrate, register the volume and start the stack")
    up_parser.add_argument("--no-build", action="store_true", help="reuse existing images")
    build_parser = sub.add_parser("build", help="build all or one first-party image")
    build_parser.add_argument("component", nargs="?", choices=sorted(SERVICES))
    sub.add_parser("status", help="show containers, readiness and URLs")
    logs_parser = sub.add_parser("logs", help="follow service logs")
    logs_parser.add_argument("service", nargs="?", choices=sorted(SERVICES) + ["postgres", "proxy", "mailpit", "migrate"])
    rebuild_parser = sub.add_parser("rebuild", help="rebuild and restart one component")
    rebuild_parser.add_argument("component", choices=sorted(SERVICES))
    sub.add_parser("stop", help="stop containers, keep volumes")
    sub.add_parser("start", help="start stopped containers")
    bootstrap_parser = sub.add_parser("bootstrap", help="create the first administrator")
    bootstrap_parser.add_argument("--name", default="Administrator")
    bootstrap_parser.add_argument("--reset", action="store_true",
                                  help="re-open a bootstrapped install that has no verified sign-in path yet")
    sub.add_parser("fixtures", help="generate synthetic music into the inbound area")
    sub.add_parser("verify", help="run end-to-end verification against the running stack")
    reset_parser = sub.add_parser("reset", help="DESTRUCTIVE: delete dev data and volumes")
    reset_parser.add_argument("--yes", action="store_true", help="confirm deletion")
    cli_parser = sub.add_parser("cli", help="run the bundled CLI against the dev stack")
    cli_parser.add_argument("args", nargs=argparse.REMAINDER)

    parsed = parser.parse_args(argv)
    handlers = {
        "doctor": doctor,
        "configure": configure,
        "up": lambda: up(no_build=parsed.no_build),
        "build": lambda: build([parsed.component] if parsed.component else None),
        "status": status,
        "logs": lambda: logs(parsed.service),
        "rebuild": lambda: rebuild(parsed.component),
        "stop": stop,
        "start": start,
        "bootstrap": lambda: bootstrap(parsed.name, parsed.reset),
        "fixtures": fixtures,
        "verify": lambda: run([sys.executable, str(ROOT / "scripts/dev_verify.py")]),
        "reset": lambda: reset(parsed.yes),
        "cli": lambda: cli_command(parsed.args),
    }
    handlers[parsed.command]()
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
