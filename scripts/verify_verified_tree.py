#!/usr/bin/env python3
"""Main-branch verified-tree reuse check (ADR-0092 C03).

On a `main` push, decide whether the merged tree is identical to a pull request
head whose trusted pull-request verification runs all succeeded. Only a
positive decision with trusted GitHub check-run/workflow-run evidence reuses
the PR verification; everything else outputs `reuse=false` so the caller runs
the fail-closed full matrix.

The decision uses GitHub REST API data, not branch-authored artifacts:

1. exactly one merged PR must be associated with the pushed commit and its
   `merge_commit_sha` must equal the pushed commit SHA;
2. the pushed commit tree SHA must equal the PR head commit tree SHA;
3. the PR must not modify trusted CI/release tooling paths (`.github/**`,
   `scripts/**`) that could alter the verification itself;
4. for the PR head SHA, every `pull_request`/`merge_group` workflow run must be
   completed successfully and produced by a trusted verification workflow
   (`pr-gate.yml` or `analysis.yml`), with at least one run for each.

API or network errors fail closed to `reuse=false` with a recorded reason.
"""

from __future__ import annotations

import argparse
import fnmatch
import json
import os
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

TRUSTED_TOOLING_PATTERNS = (".github/**", "scripts/**")
REQUIRED_WORKFLOWS = (".github/workflows/pr-gate.yml", ".github/workflows/analysis.yml")
PR_EVENTS = frozenset({"pull_request", "merge_group"})


class GitHubError(RuntimeError):
    def __init__(self, status: int, message: str):
        super().__init__(f"GitHub API HTTP {status}: {message}")
        self.status = status


class GitHubClient:
    def __init__(self, api_url: str, token: str, repository: str):
        self.api_url = api_url.rstrip("/")
        self.token = token
        self.repository = repository

    def get(self, path: str, params: dict[str, str] | None = None):
        url = f"{self.api_url}/repos/{self.repository}/{path.lstrip('/')}"
        if params:
            url += "?" + urllib.parse.urlencode(params)
        request = urllib.request.Request(
            url,
            headers={
                "Accept": "application/vnd.github+json",
                "Authorization": f"Bearer {self.token}",
                "X-GitHub-Api-Version": "2022-11-28",
                "User-Agent": "melodee-verified-tree",
            },
        )
        try:
            with urllib.request.urlopen(request, timeout=30) as response:
                return json.load(response)
        except urllib.error.HTTPError as exc:
            body = exc.read().decode("utf-8", "replace")
            raise GitHubError(exc.code, body[:500]) from exc
        except urllib.error.URLError as exc:
            raise GitHubError(0, str(exc.reason)) from exc

    def paginate(self, path: str, key: str, params: dict[str, str] | None = None) -> list[dict]:
        items: list[dict] = []
        page = 1
        while True:
            query = dict(params or {})
            query.update({"per_page": "100", "page": str(page)})
            payload = self.get(path, query)
            batch = payload if isinstance(payload, list) else (
                payload.get(key) if isinstance(payload, dict) else None
            )
            if not isinstance(batch, list):
                raise RuntimeError(f"GitHub response {path} omitted list field {key!r}")
            items.extend(item for item in batch if isinstance(item, dict))
            if len(batch) < 100:
                return items
            page += 1


def matches(path: str, patterns: tuple[str, ...]) -> bool:
    return any(fnmatch.fnmatchcase(path, pattern) for pattern in patterns)


def assess_reuse(
    *,
    repository: str,
    pushed_sha: str,
    pulled_requests: list[dict],
    main_tree_sha: str | None,
    pr_head_tree_sha: str | None,
    changed_files: list[str],
    workflow_runs: list[dict],
) -> tuple[bool, list[str]]:
    reasons: list[str] = []
    merged = [
        pr for pr in pulled_requests
        if pr.get("state") == "closed" and pr.get("merged_at")
        and pr.get("merge_commit_sha") == pushed_sha
    ]
    if len(merged) != 1:
        reasons.append(
            f"expected exactly one merged PR with merge_commit_sha == {pushed_sha}; found {len(merged)}"
        )
        return False, reasons
    pr = merged[0]
    pr_head = pr.get("head", {}).get("sha")
    if not isinstance(pr_head, str) or len(pr_head) != 40:
        reasons.append("merged PR head SHA is missing or malformed")
        return False, reasons
    if not main_tree_sha or not pr_head_tree_sha or main_tree_sha != pr_head_tree_sha:
        reasons.append(
            f"tree mismatch: main tree {main_tree_sha or 'missing'} != PR head tree {pr_head_tree_sha or 'missing'}"
        )
        return False, reasons

    blocked = sorted(path for path in changed_files if matches(path, TRUSTED_TOOLING_PATTERNS))
    if blocked:
        reasons.append(
            "PR modifies trusted CI/release tooling paths; full matrix required: " + ", ".join(blocked[:10])
        )
        return False, reasons

    relevant = [run for run in workflow_runs if run.get("event") in PR_EVENTS]
    if not relevant:
        reasons.append("no pull_request/merge_group workflow runs found for the PR head")
        return False, reasons

    seen_paths: set[str] = set()
    for run in relevant:
        path = str(run.get("path") or "")
        event = run.get("event")
        run_sha = run.get("head_sha")
        status = run.get("status")
        conclusion = run.get("conclusion")
        head_repo = (run.get("head_repository") or {}).get("full_name")
        repo = (run.get("repository") or {}).get("full_name")
        if path not in REQUIRED_WORKFLOWS:
            reasons.append(f"untrusted workflow path {path!r} ran for the PR head")
            continue
        if run_sha != pr_head:
            reasons.append(f"workflow {path} head_sha {run_sha!r} != PR head {pr_head}")
            continue
        if head_repo and head_repo != repository:
            reasons.append(f"workflow {path} came from foreign repository {head_repo}")
            continue
        if repo and repo != repository:
            reasons.append(f"workflow {path} belongs to foreign repository {repo}")
            continue
        if status != "completed" or conclusion != "success":
            reasons.append(f"workflow {path} on {event} was {status}/{conclusion}")
            continue
        seen_paths.add(path)
    missing = [path for path in REQUIRED_WORKFLOWS if path not in seen_paths]
    if missing:
        reasons.append("missing successful trusted PR verification: " + ", ".join(missing))
    if reasons:
        return False, reasons
    reasons.append(
        f"reused PR verification: tree {main_tree_sha} matches PR #{pr.get('number')} head {pr_head}; "
        f"trusted workflows successful: {', '.join(sorted(seen_paths))}"
    )
    return True, reasons


def verify(client: GitHubClient, repository: str, sha: str) -> tuple[bool, list[str]]:
    prs = client.get(f"commits/{sha}/pulls")
    if not isinstance(prs, list):
        raise RuntimeError("commit pulls response is not a list")
    merged = [
        pr for pr in prs
        if pr.get("state") == "closed" and pr.get("merged_at")
        and pr.get("merge_commit_sha") == sha
    ]
    if len(merged) != 1:
        return assess_reuse(
            repository=repository, pushed_sha=sha, pulled_requests=prs if isinstance(prs, list) else [],
            main_tree_sha=None, pr_head_tree_sha=None, changed_files=[], workflow_runs=[],
        )
    pr = merged[0]
    number = pr.get("number")
    pr_head = pr.get("head", {}).get("sha")
    main_commit = client.get(f"git/commits/{sha}")
    main_tree = main_commit.get("tree", {}).get("sha") if isinstance(main_commit, dict) else None
    pr_commit = client.get(f"git/commits/{pr_head}") if isinstance(pr_head, str) else {}
    pr_tree = pr_commit.get("tree", {}).get("sha") if isinstance(pr_commit, dict) else None
    changed_files = [
        str(item.get("filename"))
        for item in client.paginate(f"pulls/{number}/files", "files")
        if isinstance(item, dict) and item.get("filename")
    ]
    workflow_runs = []
    for run in client.paginate("actions/runs", "workflow_runs", {"head_sha": str(pr_head)}):
        workflow_runs.append(run)
    return assess_reuse(
        repository=repository,
        pushed_sha=sha,
        pulled_requests=prs,
        main_tree_sha=main_tree if isinstance(main_tree, str) else None,
        pr_head_tree_sha=pr_tree if isinstance(pr_tree, str) else None,
        changed_files=changed_files,
        workflow_runs=workflow_runs,
    )


def write_github_output(path: str, reuse: bool) -> None:
    with Path(path).open("a", encoding="utf-8") as handle:
        handle.write(f"reuse={'true' if reuse else 'false'}\n")


def summary_markdown(reuse: bool, reasons: list[str]) -> str:
    lines = ["## Verified-tree reuse (ADR-0092)", ""]
    lines.append(f"- Decision: **{'reuse PR verification' if reuse else 'full matrix required'}**")
    lines.extend(f"- {reason}" for reason in reasons)
    return "\n".join(lines) + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--api-url", default=os.environ.get("GITHUB_API_URL", "https://api.github.com"))
    parser.add_argument("--repository", default=os.environ.get("GITHUB_REPOSITORY"))
    parser.add_argument("--sha", default=os.environ.get("GITHUB_SHA"))
    parser.add_argument("--token", default=os.environ.get("GITHUB_TOKEN"))
    parser.add_argument("--github-output", help="append reuse=true|false to this file")
    parser.add_argument("--summary", help="append Markdown summary to this file")
    args = parser.parse_args(argv)
    if not args.repository or "/" not in args.repository:
        parser.error("--repository/GITHUB_REPOSITORY must be owner/name")
    if not args.sha:
        parser.error("--sha/GITHUB_SHA is required")
    if not args.token:
        parser.error("--token/GITHUB_TOKEN is required")

    try:
        client = GitHubClient(args.api_url, args.token, args.repository)
        reuse, reasons = verify(client, args.repository, args.sha)
    except Exception as exc:  # fail closed to the full matrix, but keep the reason visible
        reuse = False
        reasons = [f"verified-tree check failed closed: {exc}"]
    if args.github_output:
        write_github_output(args.github_output, reuse)
    if args.summary:
        with Path(args.summary).open("a", encoding="utf-8") as handle:
            handle.write(summary_markdown(reuse, reasons))
    print(summary_markdown(reuse, reasons), end="")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
