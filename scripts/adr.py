#!/usr/bin/env python3
"""Validate Melodee's authoritative ADR repository.

The policy is defined by ``design/ADR/README.md`` and the mandatory record
format by ``design/ADR/0000-template.md``. This validator is deliberately
dependency-light: it uses only the Python standard library and Git for the
optional historical-integrity baseline.

    python3 scripts/adr.py check
    python3 scripts/adr.py check --baseline-ref origin/main
    python3 scripts/adr.py check --json

Checks:

* canonical location and case (``design/ADR/`` only);
* flat layout (no subdirectories, symlinks or non-Markdown files);
* identifiers, filenames, headings and reserved ``0000``;
* mandatory front-matter schema and all fourteen body sections;
* lifecycle and approval evidence, with explicitly tracked legacy exceptions;
* relationship validity, reciprocity and replacement/refinement cycles;
* relative Markdown links inside records;
* the complete, ordered, stale-free README index;
* root/component ``AGENTS.md`` references to the canonical policy;
* optional historical integrity against a Git baseline.

The validator establishes structure and consistency. It cannot establish that a
natural-language decision is semantically correct or that a claimed approval is
genuine; owner and independent review remain required for those matters.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

ADR_DIR = "design/ADR"
INDEX_PATH = "design/ADR/README.md"
TEMPLATE_PATH = "design/ADR/0000-template.md"
EXCEPTIONS_PATH = "design/evidence/adr-migration/legacy-exceptions.json"
AUTHORIZATIONS_PATH = "design/evidence/adr-governance/authorizations.json"
CROSSWALK_PATH = "design/evidence/adr-migration/crosswalk.json"

# The only ADRs that may carry a legacy approval exception. This list is fixed
# to the 2026-12-05 migration set; additions for new records are rejected so an
# agent cannot manufacture a migration exception to bypass approval evidence.
MIGRATION_EXCEPTION_ADRS = frozenset({
    "ADR-0001",
    "ADR-0007", "ADR-0008", "ADR-0009", "ADR-0010", "ADR-0011", "ADR-0012",
    "ADR-0013", "ADR-0014", "ADR-0015", "ADR-0016", "ADR-0017",
    "ADR-0024", "ADR-0025", "ADR-0026", "ADR-0027", "ADR-0028", "ADR-0029",
    "ADR-0030", "ADR-0031",
    "ADR-0032", "ADR-0033", "ADR-0034", "ADR-0035", "ADR-0036", "ADR-0037",
})

STATUSES = ("Proposed", "Accepted", "Rejected", "Superseded")
RECORD_KINDS = ("decision", "as-built")
SCOPES = ("platform", "cross-component", "component")

STATUS_EXTRA_REQUIREMENTS = {
    "Proposed": ("date_proposed",),
    "Accepted": ("date_accepted",),
    "Rejected": ("date_rejected",),
    "Superseded": ("date_superseded", "superseded_by"),
}

REQUIRED_FIELDS = (
    "id", "title", "status", "record_kind", "scope", "components", "categories",
    "summary", "date_recorded", "date_proposed", "date_accepted", "date_rejected",
    "date_superseded", "decision_authority", "decision_reference",
    "status_authority", "status_reference", "supersedes", "superseded_by",
    "amends", "amended_by", "refines", "related_adrs", "legacy_ids", "qualification",
)
LIST_FIELDS = (
    "components", "categories", "supersedes", "superseded_by", "amends",
    "amended_by", "refines", "related_adrs", "legacy_ids",
)
RELATIONSHIP_FIELDS = ("supersedes", "superseded_by", "amends", "amended_by", "refines")

# Historical-integrity fingerprint. ``qualification`` and ``summary`` are
# mutable evidence/description fields; the remaining metadata is decision-bearing.
METADATA_FINGERPRINT_FIELDS = (
    "id", "title", "status", "record_kind", "scope", "components", "categories",
    "date_recorded", "date_proposed", "date_accepted", "date_rejected",
    "date_superseded", "decision_authority", "decision_reference",
    "status_authority", "status_reference", "supersedes", "superseded_by",
    "amends", "amended_by", "refines", "related_adrs", "legacy_ids",
)

APPROVAL_FIELDS = (
    "date_accepted", "decision_authority", "decision_reference",
    "status_authority", "status_reference",
)

SECTIONS = (
    (1, "Context and problem statement"),
    (2, "Requirements and decision drivers"),
    (3, "Alternatives considered"),
    (4, "Decision"),
    (5, "Rationale"),
    (6, "Binding architectural constraints and invariants"),
    (7, "Consequences and trade-offs"),
    (8, "Security, privacy and data integrity"),
    (9, "Performance, memory and operational implications"),
    (10, "Implementation, migration and recovery"),
    (11, "Verification and architectural fitness"),
    (12, "Related decisions and references"),
    (13, "Decision authority and lifecycle history"),
    (14, "As-built reconstruction and outstanding decisions"),
)
SECTION_TITLES = dict(SECTIONS)
SECTION7_SUBSECTIONS = (
    "Positive consequences",
    "Negative consequences and risks",
    "Compatibility and product behavior",
)
TABLE_HEADERS = {
    2: ("Requirement or constraint", "Source/reference", "Impact on this decision"),
    3: ("Alternative", "Advantages", "Disadvantages and risks", "Disposition"),
    6: ("Constraint ID", "Required or prohibited behavior", "Verification reference"),
    11: ("Verification ID", "Constraint(s)", "Test/check or review method",
         "Expected result", "Evidence/status"),
    12: ("Relationship", "Reference", "Explanation"),
    13: ("Date", "Event", "Authority", "Reference / explanation"),
}

FILE_RE = re.compile(r"^(\d{4})-([a-z0-9]+(?:-[a-z0-9]+)*)\.md$")
ID_RE = re.compile(r"^ADR-(\d{4})$")
ISO_DATE_RE = re.compile(r"^\d{4}-\d{2}-\d{2}$")
HEADING_RE = re.compile(r"^# ADR (\d{4}) — (.+)$")
SECTION_RE = re.compile(r"^## (\d+)\. (.+)$")
SUBSECTION_RE = re.compile(r"^### (.+)$")
INDEX_ROW_RE = re.compile(
    r"^\|\s*\[(ADR-\d{4})\]\(([^)]+)\)\s*\|\s*(.*?)\s*\|\s*(.*?)\s*\|\s*(.*?)\s*\|\s*$"
)
MARKDOWN_LINK_RE = re.compile(r"\[[^\]]*\]\(([^)\s]+)\)")
PLACEHOLDER_RE = re.compile(
    r"(ADR-NNNN|\bNNNN\b|YYYY-MM-DD|\[Concise title|\[One-sentence description|"
    r"\[affected-component\]|\[Pending owner decision|TEMPLATE ONLY|\bTODO\b|\bTBD\b|"
    r"\[Requirement\]|\[Option\]|\[Constraint ID\]|\[Verification ID\]|\[Date\]|"
    r"\[Describe |\[Identify |\[Explain |\[Write precise |\[Compare |\[For Proposed |"
    r"\[Benefits|\[Costs|\[Effects|\[Trust boundaries|\[Expected performance|"
    r"\[Define how|\[Record the precise|\[For an as-built)",
    re.IGNORECASE,
)
ID_LINK_RE = re.compile(r"^(?:\./)?(\d{4})-[a-z0-9-]+\.md(?:#[^)]*)?$")
IGNORED_DIR_NAMES = {
    ".git", ".hg", ".svn", "node_modules", "target", "build", "dist", "coverage",
    "__pycache__", ".venv", "venv", ".state", "dev", "artifacts", "backups", "data",
    "cli-work", ".idea", ".gradle", ".kotlin", ".ruff_cache", ".pytest_cache",
    ".review-tmp", "vendor", ".agents",
}
# `.agents` holds local coding-agent state, including harness worktrees that are
# complete checkouts with their own design/ADR directory. Those copies are not
# active decision records; the directory is gitignored tooling state and must not
# be scanned.
# Narrowly identified local historical fixtures. These are gitignored generated
# evidence/test state, not active decision records, and are excluded from local
# workspace scans. They must never be treated as an authoritative ADR directory.
HISTORICAL_FIXTURE_PREFIXES = (
    "dev/qualification/",
    "auth-ui/tests/integration/.state/",
)
GOVERNANCE_AGENTS = (
    "AGENTS.md", "api/AGENTS.md", "admin-ui/AGENTS.md", "auth-ui/AGENTS.md",
    "cli/AGENTS.md", "website/AGENTS.md",
)


@dataclass
class Adr:
    path: str
    filename_id: str
    slug: str
    meta: dict
    body: str
    sections: dict[int, str]
    subsections: dict[int, list[str]]
    title: str
    errors: list[str] = field(default_factory=list)


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def read_text(root: Path, relative: str) -> str:
    return (root / relative).read_text(encoding="utf-8")


def strip_yaml_scalar(value: str) -> object:
    value = value.strip()
    if not value:
        return None
    if value in ("null", "~", "Null", "NULL"):
        return None
    if value == "[]":
        return []
    if value == "{}":
        return {}
    if len(value) >= 2 and value[0] == value[-1] == '"':
        # Minimal double-quoted scalar support; enough for the ADR schema.
        return value[1:-1].replace('\\"', '"').replace("\\\\", "\\")
    if len(value) >= 2 and value[0] == value[-1] == "'":
        return value[1:-1].replace("''", "'")
    return value


def parse_front_matter(text: str, path: str) -> tuple[dict, str, list[str]]:
    """Parse the template's restricted YAML subset; return (meta, body, errors)."""
    errors: list[str] = []
    if not text.startswith("---\n"):
        return {}, text, [f"{path}: missing YAML front matter opened by ---"]
    end = text.find("\n---\n", 4)
    if end < 0:
        return {}, text, [f"{path}: missing closing --- for YAML front matter"]
    block = text[4:end]
    body = text[end + 5:]
    meta: dict = {}
    lines = block.splitlines()
    index = 0
    while index < len(lines):
        line = lines[index]
        stripped = line.strip()
        if not stripped or stripped.startswith("#"):
            index += 1
            continue
        if line[:1].isspace():
            errors.append(f"{path}: unexpected indented front-matter line: {line!r}")
            index += 1
            continue
        match = re.match(r"^([a-z_]+):\s*(.*)$", line)
        if not match:
            errors.append(f"{path}: malformed front-matter line: {line!r}")
            index += 1
            continue
        key, raw = match.group(1), match.group(2)
        if key in meta:
            errors.append(f"{path}: duplicate front-matter field {key!r}")
        if raw == "":
            items: list[object] = []
            look = index + 1
            while look < len(lines) and re.match(r"^\s+-\s*", lines[look]):
                item_raw = re.sub(r"^\s+-\s*", "", lines[look]).strip()
                items.append(strip_yaml_scalar(item_raw))
                look += 1
            if items:
                meta[key] = items
                index = look
                continue
            meta[key] = None
        else:
            meta[key] = strip_yaml_scalar(raw)
        index += 1
    return meta, body, errors


def parse_body_sections(body: str, path: str) -> tuple[dict[int, str], dict[int, list[str]], list[str]]:
    errors: list[str] = []
    sections: dict[int, str] = {}
    subsections: dict[int, list[str]] = {}
    current: int | None = None
    buffer: list[str] = []
    in_fence = False
    for line in body.splitlines():
        if line.startswith("```"):
            in_fence = not in_fence
        if not in_fence:
            match = SECTION_RE.match(line)
            if match:
                if current is not None:
                    sections[current] = "\n".join(buffer).strip()
                current = int(match.group(1))
                title = match.group(2).strip()
                if current in sections:
                    errors.append(f"{path}: duplicate section {current}")
                if current not in SECTION_TITLES:
                    errors.append(f"{path}: unexpected section number {current}")
                elif title != SECTION_TITLES[current]:
                    errors.append(
                        f"{path}: section {current} heading is {title!r}; "
                        f"expected {SECTION_TITLES[current]!r}"
                    )
                subsections.setdefault(current, [])
                buffer = []
                continue
            sub = SUBSECTION_RE.match(line)
            if sub and current is not None:
                subsections.setdefault(current, []).append(sub.group(1).strip())
        if current is not None:
            buffer.append(line)
    if current is not None:
        sections[current] = "\n".join(buffer).strip()

    for number, title in SECTIONS:
        if number not in sections:
            errors.append(f"{path}: missing body section {number}. {title}")
    for number in list(sections):
        if not sections[number].strip():
            errors.append(f"{path}: body section {number} is empty")
    if 7 in sections:
        for expected in SECTION7_SUBSECTIONS:
            if expected not in subsections.get(7, []):
                errors.append(f"{path}: section 7 missing subsection {expected!r}")
    return sections, subsections, errors


def is_table_header(section: str, headers: tuple[str, ...]) -> bool:
    for line in section.splitlines():
        if not line.strip().startswith("|"):
            continue
        cells = [cell.strip() for cell in line.strip().strip("|").split("|")]
        if len(cells) < len(headers):
            continue
        if all(header.lower() in cell.lower() for header, cell in zip(headers, cells, strict=False)):
            return True
    return False


def load_json(path: Path, errors: list[str], label: str) -> dict:
    if not path.exists():
        return {}
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        errors.append(f"{label}: cannot read {path}: {exc}")
        return {}


def load_exceptions(root: Path, errors: list[str]) -> dict[str, set[str]]:
    document = load_json(root / EXCEPTIONS_PATH, errors, "legacy exceptions")
    entries = document.get("exceptions", []) if isinstance(document, dict) else []
    allowed: dict[str, set[str]] = {}
    if not isinstance(entries, list):
        errors.append(f"{EXCEPTIONS_PATH}: 'exceptions' must be a list")
        return allowed
    for entry in entries:
        if not isinstance(entry, dict):
            errors.append(f"{EXCEPTIONS_PATH}: each exception must be an object")
            continue
        adr = entry.get("adr")
        if not isinstance(adr, str) or not ID_RE.match(adr):
            errors.append(f"{EXCEPTIONS_PATH}: invalid exception ADR {adr!r}")
            continue
        if adr not in MIGRATION_EXCEPTION_ADRS:
            errors.append(
                f"{EXCEPTIONS_PATH}: {adr} is not an allowed legacy migration exception; "
                f"new records must provide real approval evidence"
            )
        if not entry.get("reason") or not entry.get("resolution"):
            errors.append(f"{EXCEPTIONS_PATH}: exception {adr} needs reason and resolution")
        missing = entry.get("missing")
        if not isinstance(missing, list) or not missing:
            errors.append(f"{EXCEPTIONS_PATH}: exception {adr} needs a non-empty 'missing' list")
            continue
        allowed.setdefault(adr, set()).update(str(item) for item in missing)
    return allowed


def is_ignored_path(path: Path) -> bool:
    return any(part in IGNORED_DIR_NAMES for part in path.parts)


def git_tracked_files(root: Path) -> list[str] | None:
    try:
        completed = subprocess.run(
            ["git", "-C", str(root), "ls-files", "-z"],
            capture_output=True, check=False,
        )
    except OSError:
        return None
    if completed.returncode != 0:
        return None
    return sorted(name for name in completed.stdout.decode("utf-8", "replace").split("\0") if name)


def filesystem_paths(root: Path) -> list[str]:
    paths: list[str] = []
    for directory, dirnames, filenames in os.walk(root):
        dirnames[:] = sorted(
            name for name in dirnames
            if name not in IGNORED_DIR_NAMES and not name.startswith(".git")
        )
        relative_dir = Path(directory).relative_to(root)
        if relative_dir.parts and is_ignored_path(relative_dir):
            dirnames[:] = []
            continue
        for name in sorted(filenames):
            relative = (relative_dir / name).as_posix()
            paths.append(relative)
    return paths


def canonical_location_errors(root: Path, no_git: bool) -> list[str]:
    errors: list[str] = []
    design_entries = sorted(p.name for p in (root / "design").iterdir()) if (root / "design").is_dir() else []
    if "adr" in design_entries:
        errors.append("design/adr exists: the directory name must be uppercase design/ADR")
    if "ADR" not in design_entries:
        errors.append("design/ADR is missing: the canonical ADR directory must exist")

    tracked = None if no_git else git_tracked_files(root)
    candidates = set(tracked or [])
    candidates.update(filesystem_paths(root))
    for relative in sorted(candidates):
        if relative.startswith(HISTORICAL_FIXTURE_PREFIXES):
            continue
        parts = Path(relative).parts
        for position, part in enumerate(parts):
            if part.lower() != "adr":
                continue
            parent = parts[:position]
            valid = len(parent) == 1 and parent[0] == "design" and part == "ADR"
            if not valid:
                errors.append(
                    f"{relative}: noncanonical ADR path; every ADR must be a direct child "
                    f"of the case-sensitive design/ADR/ directory"
                )
                break
    return errors


def flat_layout_errors(root: Path) -> list[str]:
    errors: list[str] = []
    directory = root / ADR_DIR
    if not directory.is_dir():
        return ["design/ADR is not a directory"]
    for entry in sorted(directory.iterdir(), key=lambda item: item.name):
        if entry.is_symlink():
            errors.append(f"{entry.relative_to(root)}: symlinks are prohibited inside design/ADR/")
        elif entry.is_dir():
            errors.append(f"{entry.relative_to(root)}: subdirectories are prohibited inside design/ADR/")
        elif entry.suffix != ".md":
            errors.append(f"{entry.relative_to(root)}: only Markdown files are permitted inside design/ADR/")
    return errors


def parse_adr(root: Path, relative: str) -> tuple[Adr | None, list[str]]:
    errors: list[str] = []
    path = root / relative
    try:
        text = path.read_text(encoding="utf-8")
    except OSError as exc:
        return None, [f"{relative}: cannot read: {exc}"]
    filename = Path(relative).name
    match = FILE_RE.match(filename)
    if not match:
        return None, [f"{relative}: filename must match NNNN-short-kebab-case-title.md"]
    filename_id, slug = match.group(1), match.group(2)
    meta, body, front_errors = parse_front_matter(text, relative)
    errors.extend(front_errors)
    sections, subsections, body_errors = parse_body_sections(body, relative)
    errors.extend(body_errors)
    heading = None
    for line in body.splitlines():
        candidate = HEADING_RE.match(line)
        if candidate:
            heading = candidate
            break
    if heading is None:
        errors.append(f"{relative}: missing '# ADR NNNN — Title' heading")
        title = ""
    else:
        title = heading.group(2).strip()
    adr = Adr(relative, filename_id, slug, meta, body, sections, subsections, title, [])
    adr.errors = errors
    return adr, errors


def validate_identity(adr: Adr) -> list[str]:
    errors: list[str] = list(adr.errors)
    filename_id = adr.filename_id
    meta_id = adr.meta.get("id")
    if not isinstance(meta_id, str) or not ID_RE.match(meta_id):
        errors.append(f"{adr.path}: id must be ADR-NNNN, got {meta_id!r}")
    elif meta_id != f"ADR-{filename_id}":
        errors.append(f"{adr.path}: id {meta_id} does not match filename {filename_id}")
    heading = HEADING_RE.search(adr.body)
    if heading and heading.group(1) != filename_id:
        errors.append(f"{adr.path}: heading id {heading.group(1)} does not match filename {filename_id}")
    if not adr.title:
        errors.append(f"{adr.path}: title is empty or heading is malformed")
    elif adr.meta.get("title") != adr.title:
        errors.append(
            f"{adr.path}: front-matter title {adr.meta.get('title')!r} "
            f"does not match heading title {adr.title!r}"
        )
    if filename_id == "0000":
        errors.append(f"{adr.path}: identifier 0000 is reserved permanently for the template")
    return errors


def validate_schema(adr: Adr) -> list[str]:
    errors: list[str] = []
    meta = adr.meta
    for field_name in REQUIRED_FIELDS:
        if field_name not in meta:
            errors.append(f"{adr.path}: missing required front-matter field {field_name!r}")
    for field_name in meta:
        if field_name not in REQUIRED_FIELDS:
            errors.append(f"{adr.path}: unknown front-matter field {field_name!r}")
    for field_name in LIST_FIELDS:
        value = meta.get(field_name)
        if value is not None and not isinstance(value, list):
            errors.append(f"{adr.path}: {field_name} must be a list")
    for field_name in ("title", "summary", "qualification"):
        value = meta.get(field_name)
        if not isinstance(value, str) or not value.strip():
            errors.append(f"{adr.path}: {field_name} must be a non-empty string")
    if meta.get("status") not in STATUSES:
        errors.append(f"{adr.path}: status must be one of {', '.join(STATUSES)}")
    if meta.get("record_kind") not in RECORD_KINDS:
        errors.append(f"{adr.path}: record_kind must be one of {', '.join(RECORD_KINDS)}")
    if meta.get("scope") not in SCOPES:
        errors.append(f"{adr.path}: scope must be one of {', '.join(SCOPES)}")
    components = meta.get("components")
    if isinstance(components, list):
        if not components:
            errors.append(f"{adr.path}: components must not be empty")
        for component in components:
            if not isinstance(component, str) or not re.fullmatch(r"[a-z0-9-]+", component):
                errors.append(f"{adr.path}: invalid component identifier {component!r}")
        if meta.get("scope") == "component" and len(components) != 1:
            errors.append(f"{adr.path}: component-scoped ADRs must name exactly one component")
        if meta.get("scope") == "cross-component" and len(components) < 2:
            errors.append(f"{adr.path}: cross-component ADRs must name at least two components")
    categories = meta.get("categories")
    if isinstance(categories, list):
        if not categories:
            errors.append(f"{adr.path}: categories must not be empty")
        for category in categories:
            if not isinstance(category, str) or not re.fullmatch(r"[a-z0-9-]+", category):
                errors.append(f"{adr.path}: invalid category {category!r}")
    for field_name in ("date_recorded", "date_proposed", "date_accepted", "date_rejected", "date_superseded"):
        value = meta.get(field_name)
        if value is not None:
            if not isinstance(value, str) or not ISO_DATE_RE.match(value):
                errors.append(f"{adr.path}: {field_name} must be YYYY-MM-DD or null")
    for field_name in adr.sections:
        if PLACEHOLDER_RE.search(adr.sections[field_name]):
            errors.append(f"{adr.path}: unresolved template placeholder in section {field_name}")
    for field_name in TABLE_HEADERS:
        if field_name in adr.sections and not is_table_header(adr.sections[field_name], TABLE_HEADERS[field_name]):
            errors.append(f"{adr.path}: section {field_name} is missing the template table header")
    if PLACEHOLDER_RE.search(str(meta)):
        errors.append(f"{adr.path}: unresolved template placeholder in front matter")
    return errors


def validate_lifecycle(adr: Adr, exceptions: dict[str, set[str]]) -> list[str]:
    errors: list[str] = []
    meta = adr.meta
    status = meta.get("status")
    if not isinstance(status, str):
        return errors
    allowed_exceptions = exceptions.get(meta.get("id", ""), set())
    if not meta.get("date_recorded"):
        errors.append(f"{adr.path}: date_recorded is mandatory")
    for field_name in STATUS_EXTRA_REQUIREMENTS.get(status, ()):
        value = meta.get(field_name)
        if field_name in allowed_exceptions:
            continue
        if field_name == "superseded_by":
            if not isinstance(value, list) or not value:
                errors.append(f"{adr.path}: Superseded ADRs require a non-empty superseded_by")
        elif not value:
            errors.append(f"{adr.path}: {status} ADRs require {field_name}")
    if status == "Proposed":
        for field_name in ("date_accepted", "date_rejected", "date_superseded"):
            if meta.get(field_name):
                errors.append(f"{adr.path}: Proposed ADRs must not set {field_name}")
        if meta.get("superseded_by"):
            errors.append(f"{adr.path}: Proposed ADRs must not set superseded_by")
        if meta.get("date_proposed") and meta.get("date_accepted"):
            pass
    if status == "Accepted":
        if meta.get("date_rejected") or meta.get("date_superseded"):
            errors.append(f"{adr.path}: Accepted ADRs must not set rejection/supersession dates")
        if meta.get("superseded_by"):
            errors.append(f"{adr.path}: Accepted ADRs must not set superseded_by")
        for field_name in APPROVAL_FIELDS:
            if not meta.get(field_name) and field_name not in allowed_exceptions:
                errors.append(
                    f"{adr.path}: Accepted ADR is missing approval evidence field {field_name}; "
                    f"record an explicit legacy exception if it was never preserved"
                )
    if status == "Rejected":
        if meta.get("date_accepted") or meta.get("date_superseded"):
            errors.append(f"{adr.path}: Rejected ADRs must not set acceptance/supersession dates")
        for field_name in ("date_rejected", "status_authority", "status_reference"):
            if not meta.get(field_name) and field_name not in allowed_exceptions:
                errors.append(f"{adr.path}: Rejected ADR is missing {field_name}")
    if status == "Superseded":
        if meta.get("date_rejected"):
            errors.append(f"{adr.path}: Superseded ADRs must not set date_rejected")
        for field_name in ("date_superseded", "status_authority", "status_reference"):
            if not meta.get(field_name) and field_name not in allowed_exceptions:
                errors.append(f"{adr.path}: Superseded ADR is missing {field_name}")
        for field_name in ("date_accepted", "decision_authority", "decision_reference"):
            if not meta.get(field_name) and field_name not in allowed_exceptions:
                errors.append(
                    f"{adr.path}: Superseded ADR is missing historical approval field {field_name}; "
                    f"record an explicit legacy exception if it was never preserved"
                )
    date_proposed = meta.get("date_proposed")
    date_accepted = meta.get("date_accepted")
    date_superseded = meta.get("date_superseded")
    if date_proposed and date_accepted and date_proposed > date_accepted:
        errors.append(f"{adr.path}: date_proposed {date_proposed} is after date_accepted {date_accepted}")
    if date_accepted and date_superseded and date_accepted > date_superseded:
        errors.append(f"{adr.path}: date_accepted {date_accepted} is after date_superseded {date_superseded}")
    for field_name in sorted(allowed_exceptions):
        if field_name not in REQUIRED_FIELDS:
            errors.append(f"{adr.path}: legacy exception names unknown field {field_name!r}")
        elif field_name != "superseded_by" and meta.get(field_name) not in (None, "", []):
            errors.append(
                f"{adr.path}: stale legacy exception for {field_name!r}; the field is now populated"
            )
    return errors


def validate_content(adr: Adr) -> list[str]:
    errors: list[str] = []
    for number in (1, 4, 5, 6, 11, 13, 14):
        text = adr.sections.get(number, "")
        if len(text.strip()) < 20:
            errors.append(f"{adr.path}: section {number} lacks substantive content")
    if adr.meta.get("record_kind") == "as-built":
        marker = "as-built"
        if marker not in adr.body.lower():
            errors.append(f"{adr.path}: as-built ADRs must identify themselves as reconstructions")
    return errors


def validate_relationships(records: dict[str, Adr]) -> list[str]:
    errors: list[str] = []
    known = set(records)
    for adr_id, adr in records.items():
        meta = adr.meta
        for field_name in RELATIONSHIP_FIELDS + ("related_adrs",):
            values = meta.get(field_name)
            if not isinstance(values, list):
                continue
            for target in values:
                if not isinstance(target, str) or not ID_RE.match(target):
                    errors.append(f"{adr.path}: {field_name} contains invalid ADR id {target!r}")
                    continue
                if target == adr_id:
                    errors.append(f"{adr.path}: {field_name} must not reference itself")
                if target not in known:
                    errors.append(f"{adr.path}: {field_name} references unresolved ADR {target}")
        for target in meta.get("supersedes") or []:
            if target not in known:
                continue
            other = records[target]
            if adr_id not in (other.meta.get("superseded_by") or []):
                errors.append(f"{adr.path}: supersedes {target} but {target} does not list {adr_id} in superseded_by")
            if other.meta.get("status") != "Superseded":
                errors.append(f"{adr.path}: supersedes {target} but {target} is not Superseded")
            if meta.get("status") != "Accepted":
                errors.append(f"{adr.path}: supersedes {target} but the successor is not Accepted")
        for target in meta.get("superseded_by") or []:
            if target not in known:
                continue
            other = records[target]
            if adr_id not in (other.meta.get("supersedes") or []):
                errors.append(f"{adr.path}: superseded_by {target} but {target} does not list {adr_id} in supersedes")
            if other.meta.get("status") != "Accepted":
                errors.append(f"{adr.path}: superseded_by {target} is not an Accepted successor")
        for target in meta.get("amends") or []:
            if target not in known:
                continue
            other = records[target]
            if adr_id not in (other.meta.get("amended_by") or []):
                errors.append(f"{adr.path}: amends {target} but {target} does not list {adr_id} in amended_by")
        for target in meta.get("amended_by") or []:
            if target not in known:
                continue
            other = records[target]
            if adr_id not in (other.meta.get("amends") or []):
                errors.append(f"{adr.path}: amended_by {target} but {target} does not list {adr_id} in amends")
        for target in meta.get("refines") or []:
            if target not in known:
                continue
            if target == adr_id:
                errors.append(f"{adr.path}: refines itself")
    errors.extend(relationship_cycle_errors(records))
    return errors


def relationship_cycle_errors(records: dict[str, Adr]) -> list[str]:
    """Detect cycles in directed replacement, amendment and refinement chains.

    ``supersedes``/``superseded_by`` and ``amends``/``amended_by`` are reciprocal
    views of one relationship, so only the forward field is used for the graph;
    using both would report every valid reciprocal pair as a two-node cycle.
    """
    errors: list[str] = []
    for label, field_name in (
        ("replacement", "supersedes"),
        ("amendment", "amends"),
        ("refinement", "refines"),
    ):
        edges: dict[str, set[str]] = {}
        for adr_id, adr in records.items():
            edges[adr_id] = {
                target for target in (adr.meta.get(field_name) or [])
                if isinstance(target, str) and target in records
            }
        state: dict[str, int] = {}

        def visit(node: str, stack: list[str], *, state=state, edges=edges, label=label) -> None:
            state[node] = 1
            stack.append(node)
            for target in sorted(edges.get(node, ())):
                if state.get(target) == 1:
                    cycle = " -> ".join(stack[stack.index(target):] + [target])
                    errors.append(f"{label} relationship cycle detected: {cycle}")
                elif state.get(target, 0) == 0:
                    visit(target, stack)
            stack.pop()
            state[node] = 2

        for node in sorted(records):
            if state.get(node, 0) == 0:
                visit(node, [])
    return errors


def validate_legacy_ids(records: dict[str, Adr]) -> list[str]:
    errors: list[str] = []
    seen: dict[str, str] = {}
    for adr_id, adr in records.items():
        for legacy in adr.meta.get("legacy_ids") or []:
            if not isinstance(legacy, str) or not legacy.strip():
                errors.append(f"{adr.path}: invalid legacy_ids entry {legacy!r}")
                continue
            key = legacy.strip()
            if key in seen and seen[key] != adr_id:
                errors.append(f"{adr.path}: legacy id {key} is also claimed by {seen[key]}")
            seen[key] = adr_id
    return errors


def validate_links(root: Path, adr: Adr) -> list[str]:
    errors: list[str] = []
    for target in MARKDOWN_LINK_RE.findall(adr.body):
        if re.match(r"^[a-z][a-z0-9+.-]*:", target, re.IGNORECASE) or target.startswith("#"):
            continue
        clean = target.split("#", 1)[0]
        if not clean:
            continue
        resolved = (root / ADR_DIR / clean) if not clean.startswith("/") else (root / clean.lstrip("/"))
        if not resolved.exists():
            errors.append(f"{adr.path}: broken relative link {target!r}")
    return errors


def parse_index(root: Path) -> tuple[dict[str, tuple[str, str, str]], list[str]]:
    errors: list[str] = []
    try:
        text = read_text(root, INDEX_PATH)
    except OSError as exc:
        return {}, [f"{INDEX_PATH}: cannot read: {exc}"]
    begin = text.find("<!-- ADR-INDEX:BEGIN -->")
    end = text.find("<!-- ADR-INDEX:END -->")
    if begin < 0 or end < 0 or end <= begin:
        return {}, [f"{INDEX_PATH}: missing ADR-INDEX:BEGIN/END markers"]
    block = text[begin + len("<!-- ADR-INDEX:BEGIN -->"):end]
    rows: dict[str, tuple[str, str, str]] = {}
    order: list[str] = []
    for line in block.splitlines():
        if not line.strip():
            continue
        stripped = line.strip()
        if re.match(r"^\|\s*ADR\s*\|", stripped, re.IGNORECASE):
            continue
        if stripped.startswith("|") and "ADR-INDEX" in stripped:
            continue
        match = INDEX_ROW_RE.match(stripped)
        if not match:
            if stripped.startswith("|") and not re.match(r"^\|[\s:|-]+\|$", stripped):
                errors.append(f"{INDEX_PATH}: malformed index row {stripped!r}")
            continue
        adr_id, link, title, status, qualification = match.groups()
        if adr_id in rows:
            errors.append(f"{INDEX_PATH}: duplicate index entry for {adr_id}")
            continue
        if not ID_LINK_RE.match(link):
            errors.append(f"{INDEX_PATH}: {adr_id} link must point to a flat NNNN-*.md ADR file")
        rows[adr_id] = (link, title, status, qualification)
        order.append(adr_id)
    if order != sorted(order):
        errors.append(f"{INDEX_PATH}: index entries must be ordered numerically")
    return rows, errors


def validate_index(root: Path, records: dict[str, Adr]) -> list[str]:
    errors: list[str] = []
    rows, index_errors = parse_index(root)
    errors.extend(index_errors)
    if not rows:
        return errors + [f"{INDEX_PATH}: index contains no ADR entries"]
    for adr_id, adr in records.items():
        if adr_id not in rows:
            errors.append(f"{INDEX_PATH}: missing index entry for {adr_id}")
            continue
        link, title, status, qualification = rows[adr_id]
        expected_link = Path(adr.path).name
        if link.lstrip("./") != expected_link:
            errors.append(f"{INDEX_PATH}: {adr_id} links to {link!r}; expected {expected_link!r}")
        if title != adr.meta.get("title"):
            errors.append(f"{INDEX_PATH}: {adr_id} title does not match ADR metadata")
        if status != adr.meta.get("status"):
            errors.append(f"{INDEX_PATH}: {adr_id} status {status!r} does not match ADR metadata")
        if not qualification.strip():
            errors.append(f"{INDEX_PATH}: {adr_id} needs a scope/qualification cell")
        elif adr.meta.get("scope") not in qualification:
            errors.append(f"{INDEX_PATH}: {adr_id} scope/qualification cell must include scope {adr.meta.get('scope')!r}")
    for adr_id in rows:
        if adr_id not in records:
            errors.append(f"{INDEX_PATH}: entry {adr_id} does not correspond to a real ADR")
    return errors


def governance_errors(root: Path) -> list[str]:
    errors: list[str] = []
    for relative in GOVERNANCE_AGENTS:
        path = root / relative
        if not path.exists():
            errors.append(f"{relative}: required governance instructions are missing")
            continue
        text = path.read_text(encoding="utf-8")
        if "design/ADR" not in text:
            errors.append(f"{relative}: must reference the canonical design/ADR/ policy")
        for line in text.splitlines():
            if "design/adr/" not in line:
                continue
            lowered = line.lower()
            # A prohibition statement is compliant; a routing reference is not.
            if any(marker in lowered for marker in (
                "prohibited", "must not", "forbidden", "obsolete", "never create",
                "not an alternative", "lowercase",
            )):
                continue
            errors.append(f"{relative}: contains the obsolete lowercase design/adr/ path")
    root_agents = root / "AGENTS.md"
    if root_agents.exists():
        text = root_agents.read_text(encoding="utf-8")
        for expected in ("design/ADR/README.md", "design/ADR/0000-template.md"):
            if expected not in text:
                errors.append(f"AGENTS.md: must reference {expected}")
    return errors


def template_errors(root: Path) -> list[str]:
    path = root / TEMPLATE_PATH
    if not path.exists():
        return [f"{TEMPLATE_PATH}: mandatory template is missing"]
    text = path.read_text(encoding="utf-8")
    errors: list[str] = []
    if "id: ADR-NNNN" not in text:
        errors.append(f"{TEMPLATE_PATH}: reserved template id must remain ADR-NNNN")
    if "TEMPLATE ONLY" not in text:
        errors.append(f"{TEMPLATE_PATH}: must identify itself as TEMPLATE ONLY")
    for number, title in SECTIONS:
        if f"## {number}. {title}" not in text:
            errors.append(f"{TEMPLATE_PATH}: template is missing section {number}. {title}")
    for field_name in REQUIRED_FIELDS:
        if f"{field_name}:" not in text:
            errors.append(f"{TEMPLATE_PATH}: template is missing field {field_name}")
    return errors


def decision_fingerprint(adr: Adr) -> str:
    """Hash decision-bearing prose; verification/history/qualification may change."""
    parts = []
    for number in (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12):
        text = adr.sections.get(number, "")
        lines = [line.rstrip() for line in text.splitlines()]
        normalized = "\n".join(line for line in lines if line.strip())
        parts.append(f"## {number}\n{normalized}")
    return sha256_bytes("\n".join(parts).encode("utf-8"))


def metadata_fingerprint(adr: Adr) -> str:
    """Hash lifecycle, approval and relationship metadata that changes authority."""
    payload = {field_name: adr.meta.get(field_name) for field_name in METADATA_FINGERPRINT_FIELDS}
    return sha256_bytes(json.dumps(payload, sort_keys=True, default=str).encode("utf-8"))


def load_authorizations(root: Path, errors: list[str]) -> dict[str, list[dict]]:
    """Load reviewed authorizations for substantive post-migration changes."""
    document = load_json(root / AUTHORIZATIONS_PATH, errors, "substantive-change authorizations")
    entries = document.get("authorizations", []) if isinstance(document, dict) else []
    if not isinstance(entries, list):
        errors.append(f"{AUTHORIZATIONS_PATH}: 'authorizations' must be a list")
        return {}
    allowed: dict[str, list[dict]] = {}
    for entry in entries:
        if not isinstance(entry, dict):
            errors.append(f"{AUTHORIZATIONS_PATH}: each authorization must be an object")
            continue
        adr_id = entry.get("adr")
        if not isinstance(adr_id, str) or not ID_RE.match(adr_id):
            errors.append(f"{AUTHORIZATIONS_PATH}: invalid authorization ADR {adr_id!r}")
            continue
        for field_name in ("baseline_sha256", "current_sha256", "authorized_by", "authorization"):
            if not entry.get(field_name):
                errors.append(f"{AUTHORIZATIONS_PATH}: authorization {adr_id} needs {field_name}")
        allowed.setdefault(adr_id, []).append(entry)
    return allowed


def authorized_change(entry: dict, baseline_hash: str, current_hash: str) -> bool:
    return (
        entry.get("baseline_sha256") == baseline_hash
        and entry.get("current_sha256") == current_hash
        and bool(entry.get("authorized_by"))
        and bool(entry.get("authorization"))
    )


def load_crosswalk(root: Path, errors: list[str]) -> list[dict]:
    document = load_json(root / CROSSWALK_PATH, errors, "migration crosswalk")
    records = document.get("records", []) if isinstance(document, dict) else []
    if not isinstance(records, list):
        errors.append(f"{CROSSWALK_PATH}: 'records' must be a list")
        return []
    return records


def baseline_errors(root: Path, baseline_ref: str, records: dict[str, Adr]) -> list[str]:
    errors: list[str] = []
    try:
        verified = subprocess.run(
            ["git", "-C", str(root), "rev-parse", "--verify", baseline_ref],
            capture_output=True, text=True, check=False,
        )
    except OSError as exc:
        return [f"baseline {baseline_ref!r}: cannot run git: {exc}"]
    if verified.returncode != 0:
        return [f"baseline {baseline_ref!r}: ref cannot be resolved ({verified.stderr.strip()})"]
    listing = subprocess.run(
        ["git", "-C", str(root), "ls-tree", "-r", "--name-only", baseline_ref, "--", ADR_DIR, "design/adr"],
        capture_output=True, text=True, check=False,
    )
    if listing.returncode != 0:
        return [f"baseline {baseline_ref!r}: cannot list ADRs ({listing.stderr.strip()})"]
    baseline_paths = [
        name for name in listing.stdout.splitlines()
        if name.endswith(".md") and name not in (
            INDEX_PATH, TEMPLATE_PATH, "design/adr/README.md", "design/adr/0000-template.md",
            "design/adr/api/README.md", "design/adr/cli/README.md", "design/adr/auth-ui/README.md",
        )
    ]
    crosswalk = load_crosswalk(root, errors)
    if not (root / CROSSWALK_PATH).exists():
        errors.append(f"{CROSSWALK_PATH}: required for historical-integrity validation against a baseline")
    authorizations = load_authorizations(root, errors)
    by_old = {entry.get("old_path"): entry for entry in crosswalk if entry.get("old_path")}
    current_by_path = {adr.path: adr for adr in records.values()}
    for adr_id in authorizations:
        if adr_id not in records:
            errors.append(f"{AUTHORIZATIONS_PATH}: authorization references unknown ADR {adr_id}")
    for entry in crosswalk:
        if not entry.get("authorized"):
            errors.append(f"{CROSSWALK_PATH}: entry {entry.get('old_path')} must be explicitly authorized")
        if not entry.get("authorization"):
            errors.append(f"{CROSSWALK_PATH}: entry {entry.get('old_path')} needs an authorization reference")
        new_path = entry.get("new_path")
        if new_path and new_path not in current_by_path:
            errors.append(f"{CROSSWALK_PATH}: mapped target {new_path} does not exist")
    for path in baseline_paths:
        shown = subprocess.run(
            ["git", "-C", str(root), "show", f"{baseline_ref}:{path}"],
            capture_output=True, check=False,
        )
        if shown.returncode != 0:
            errors.append(f"baseline {path}: cannot read content")
            continue
        raw = shown.stdout
        raw_hash = sha256_bytes(raw)
        entry = by_old.get(path)
        # The migration authorization applies only while the baseline still has
        # the pre-migration content. Once the baseline is post-migration (for
        # example after the migration commit), the normalized comparison below
        # applies instead of freezing the file forever.
        if entry and entry.get("baseline_sha256") == raw_hash:
            expected_current = entry.get("migrated_sha256")
            target = entry.get("new_path", "")
            target_path = root / target
            if not target_path.exists():
                errors.append(f"baseline {path}: authorized migration target {target} is missing")
            elif expected_current:
                current_hash = sha256_bytes(target_path.read_bytes())
                if current_hash != expected_current:
                    allowed = any(
                        authorized_change(auth, raw_hash, current_hash)
                        for auth in authorizations.get(entry.get("new_id", ""), [])
                    )
                    if not allowed:
                        errors.append(
                            f"{target}: changed after the authorized migration; "
                            f"substantive changes require a reviewed authorization in "
                            f"{AUTHORIZATIONS_PATH}"
                        )
            continue
        current = current_by_path.get(path)
        if current is None:
            errors.append(f"baseline {path}: established ADR was deleted or renamed without authorization")
            continue
        current_bytes = (root / path).read_bytes()
        text = raw.decode("utf-8", "replace")
        if text.startswith("---\n"):
            baseline_meta, baseline_body, _ = parse_front_matter(text, path)
            baseline_sections, _, _ = parse_body_sections(baseline_body, path)
            baseline_adr = Adr(path, Path(path).stem[:4], "", baseline_meta, baseline_body,
                               baseline_sections, {}, "", [])
            prose_changed = decision_fingerprint(baseline_adr) != decision_fingerprint(current)
            metadata_changed = metadata_fingerprint(baseline_adr) != metadata_fingerprint(current)
            if prose_changed or metadata_changed:
                allowed = any(
                    authorized_change(auth, raw_hash, sha256_bytes(current_bytes))
                    for auth in authorizations.get(baseline_meta.get("id", ""), [])
                )
                if not allowed:
                    changed = []
                    if prose_changed:
                        changed.append("decision prose")
                    if metadata_changed:
                        changed.append("lifecycle/approval/relationship metadata")
                    errors.append(
                        f"{path}: substantive change to an established decision ({', '.join(changed)}) "
                        f"without a reviewed authorization in {AUTHORIZATIONS_PATH}"
                    )
        else:
            if raw != current_bytes:
                errors.append(f"{path}: substantive change to a legacy-format record without authorization")
    return errors


def check_repository(root: Path, baseline_ref: str | None = None, no_git: bool = False) -> dict:
    errors: list[str] = []
    warnings: list[str] = []
    errors.extend(canonical_location_errors(root, no_git))
    errors.extend(flat_layout_errors(root))
    errors.extend(template_errors(root))
    exceptions = load_exceptions(root, errors)
    records: dict[str, Adr] = {}
    directory = root / ADR_DIR
    if directory.is_dir():
        for path in sorted(directory.glob("*.md")):
            relative = path.relative_to(root).as_posix()
            if relative in (INDEX_PATH, TEMPLATE_PATH):
                if relative == TEMPLATE_PATH:
                    continue
                continue
            adr, parse_errors = parse_adr(root, relative)
            if adr is None:
                errors.extend(parse_errors)
                continue
            adr_errors = validate_identity(adr)
            adr_errors.extend(validate_schema(adr))
            adr_errors.extend(validate_lifecycle(adr, exceptions))
            adr_errors.extend(validate_content(adr))
            adr_errors.extend(validate_links(root, adr))
            errors.extend(adr_errors)
            adr_id = adr.meta.get("id")
            if isinstance(adr_id, str) and ID_RE.match(adr_id):
                if adr_id in records:
                    errors.append(f"{relative}: duplicate ADR id {adr_id} (also {records[adr_id].path})")
                else:
                    records[adr_id] = adr
    errors.extend(validate_relationships(records))
    errors.extend(validate_legacy_ids(records))
    errors.extend(validate_index(root, records))
    errors.extend(governance_errors(root))
    for adr_id in exceptions:
        if adr_id not in records:
            errors.append(f"{EXCEPTIONS_PATH}: exception references unknown ADR {adr_id}")
    if baseline_ref:
        errors.extend(baseline_errors(root, baseline_ref, records))
    return {
        "ok": not errors,
        "errors": errors,
        "warnings": warnings,
        "stats": {
            "adrs": len(records),
            "index_entries": len(parse_index(root)[0]),
            "legacy_exceptions": sum(len(items) for items in exceptions.values()),
        },
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", nargs="?", default="check", choices=["check"])
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--baseline-ref", help="Git ref to enforce historical integrity against")
    parser.add_argument("--no-git", action="store_true", help="scan the filesystem only (tests/fixtures)")
    parser.add_argument("--json", action="store_true", help="emit a machine-readable result")
    args = parser.parse_args()
    root = args.root.resolve()
    try:
        result = check_repository(root, baseline_ref=args.baseline_ref, no_git=args.no_git)
    except Exception as exc:  # noqa: BLE001 - a validator crash must fail the gate
        result = {"ok": False, "errors": [f"validator crashed: {exc!r}"], "warnings": [], "stats": {}}
    if args.json:
        print(json.dumps(result, indent=2, sort_keys=True))
    elif result["ok"]:
        stats = result["stats"]
        print(
            f"PASS: ADR governance ({stats.get('adrs', 0)} ADRs, "
            f"{stats.get('index_entries', 0)} index entries, "
            f"{stats.get('legacy_exceptions', 0)} legacy exception fields)."
        )
    else:
        for error in result["errors"]:
            print(f"FAIL: {error}", file=sys.stderr)
        print(f"FAIL: ADR governance ({len(result['errors'])} finding(s)).", file=sys.stderr)
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    sys.exit(main())
