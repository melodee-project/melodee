"""Regression tests for the static CI hardening gate.

The database-suite coverage check exists because the hosted API workflow ran six
of the eleven suites that the API gate declares in ``SUITE_REQUIRED_ENV``: the
gate reports the rest as coverage gaps and still exits 0, so the omission looked
green. These tests prove the check fails closed for every way that can recur and
passes only when a job with a disposable database actually runs each suite.
"""

import importlib.util
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1] / 'scripts'
sys.path.insert(0, str(SCRIPTS))


def load_gate():
    name = 'melodee_ci_hardening'
    spec = importlib.util.spec_from_file_location(name, SCRIPTS / 'ci-hardening.py')
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    sys.modules[name] = module
    try:
        spec.loader.exec_module(module)
    finally:
        sys.modules.pop(name, None)
    return module


GATE_TEMPLATE = """\
EXPECTED_SUITES = [
{expected}
]

SUITE_REQUIRED_ENV: dict[str, str] = {{
{entries}
}}


def main() -> int:
    return 0


if __name__ == "__main__":
    sys.exit(main())
"""

WORKFLOW_TEMPLATE = """\
name: sample

on:
  push:
    branches: [main]

permissions:
  contents: read

jobs:
{jobs}
"""

POSTGRES_IMAGE = 'postgres:17.6-bookworm@sha256:f3bd19c606e442c3d7bdfa8002e03fe260a1023351e0ea4598032022b68dd6e3'

SERVICE = """\
    services:
      postgres:
        image: postgres:17.6-bookworm@sha256:f3bd19c606e442c3d7bdfa8002e03fe260a1023351e0ea4598032022b68dd6e3
        ports:
          - 5432:5432
"""


def suite_job(job_id: str, tests: list[str], *, database: bool, extra_steps: str = '') -> str:
    """A job that runs ``tests`` by name; ``database`` adds the job-level URL."""
    env = (
        '    env:\n      MELODEE_TEST_DATABASE_URL: postgres://melodee:melodee@localhost:5432/melodee_test_root\n'
        if database
        else ''
    )
    steps = ''.join(f'      - name: {test}\n        run: cargo nextest run --test {test}\n' for test in tests)
    return f'  {job_id}:\n    name: {job_id}\n    runs-on: ubuntu-24.04\n{SERVICE}{env}    steps:\n{steps}{extra_steps}'


def write_minimal_release_topology(root: Path) -> None:
    workflows = root / '.github/workflows'
    for name in ('api', 'admin-ui', 'auth-ui', 'cli', 'distribution', 'website-verify'):
        workflows.joinpath(f'{name}.yml').write_text(
            f'name: {name}\non:\n  workflow_call:\n  workflow_dispatch:\n'
            'permissions:\n  contents: read\njobs:\n  check:\n    runs-on: ubuntu-24.04\n    steps: []\n',
            encoding='utf-8',
        )
    pr_tokens = ''.join(
        f'      - run: echo {token}\n'
        for token in (
            'scripts/ci_scope.py --tree-sha x --github-output y',
            './.github/workflows/api.yml', './.github/workflows/admin-ui.yml',
            './.github/workflows/auth-ui.yml', './.github/workflows/cli.yml',
            './.github/workflows/distribution.yml', './.github/workflows/website-verify.yml',
        )
    )
    workflows.joinpath('pr-gate.yml').write_text(
        'name: PR gate\non:\n  pull_request:\npermissions:\n  contents: read\njobs:\n'
        '  scope:\n    runs-on: ubuntu-24.04\n    steps:\n' + pr_tokens,
        encoding='utf-8',
    )
    verify_tokens = ''.join(
        f'      - run: echo {token}\n'
        for token in (
            'scripts/verify_verified_tree.py',
            './.github/workflows/api.yml', './.github/workflows/admin-ui.yml',
            './.github/workflows/auth-ui.yml', './.github/workflows/cli.yml',
            './.github/workflows/distribution.yml', './.github/workflows/website-verify.yml',
        )
    )
    workflows.joinpath('verify-main-tree.yml').write_text(
        'name: Verify main tree\non:\n  push:\n    branches: [main]\n'
        'permissions:\n  contents: read\njobs:\n  verify:\n    runs-on: ubuntu-24.04\n'
        '    steps:\n' + verify_tokens,
        encoding='utf-8',
    )
    workflows.joinpath('website.yml').write_text(
        'name: Website\non:\n  push:\n    branches: [main]\n'
        'permissions:\n  contents: read\njobs:\n  verify:\n    runs-on: ubuntu-24.04\n    steps: []\n',
        encoding='utf-8',
    )
    workflows.joinpath('analysis.yml').write_text(
        'name: analysis\non:\n  pull_request:\n'
        'permissions:\n  contents: read\njobs:\n  analyze:\n    runs-on: ubuntu-24.04\n    steps: []\n',
        encoding='utf-8',
    )


class CiHardeningTestCase(unittest.TestCase):
    def setUp(self):
        self.gate = load_gate()
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.root.joinpath('api/scripts').mkdir(parents=True)
        self.root.joinpath('.github/workflows').mkdir(parents=True)
        self.gate.ROOT = self.root
        self.gate.WORKFLOWS = self.root / '.github/workflows'

    def write_gate(self, suites: list[str], *, readable: bool = True) -> None:
        entries = ''.join(f'    "{suite}": "MELODEE_TEST_DATABASE_URL",\n' for suite in suites)
        expected = ''.join(f'    ("{suite}", "required", "synthetic"),\n' for suite in suites)
        text = GATE_TEMPLATE.format(expected=expected, entries=entries if readable else '')
        if not readable:
            text = 'EXPECTED_SUITES = []\n'  # no SUITE_REQUIRED_ENV at all
        self.root.joinpath('api/scripts/do-prechecks.py').write_text(text, encoding='utf-8')

    def write_workflow(self, jobs: str, name: str = 'api.yml') -> None:
        self.root.joinpath('.github/workflows', name).write_text(WORKFLOW_TEMPLATE.format(jobs=jobs), encoding='utf-8')

    def write_lock_and_compose(self) -> None:
        """The minimum the other checks in ``main()`` need, so an aggregate failure
        is attributable to the database-suite check alone."""
        self.root.joinpath('versions.lock.json').write_text(
            '{"components": {"postgres": {"source_version": "17"}}}', encoding='utf-8'
        )
        self.root.joinpath('compose.dev.yaml').write_text(
            'services:\n  postgres:\n    image: ' + POSTGRES_IMAGE + '\n', encoding='utf-8'
        )

    def write_fuzz(self, targets: list[str], declared: list[str], run: list[str]) -> None:
        (self.root / 'api/fuzz/fuzz_targets').mkdir(parents=True)
        (self.root / 'api/fuzz/seeds').mkdir(parents=True)
        for target in targets:
            self.root.joinpath(f'api/fuzz/fuzz_targets/{target}.rs').write_text('fn main() {}\n', encoding='utf-8')
        manifest = '[package]\nname = "x"\n\n[dependencies]\nlibfuzzer-sys = "0.4"\n'
        for name in declared:
            manifest += f'\n[[bin]]\nname = "{name}"\npath = "fuzz_targets/{name}.rs"\n'
        self.root.joinpath('api/fuzz/Cargo.toml').write_text(manifest, encoding='utf-8')
        runs = ''.join(
            f'      - name: fuzz: {name}\n        run: >-\n          cargo +nightly fuzz run {name} '
            f'corpus/{name} seeds/{name}\n          -max_total_time=30\n'
            for name in run
        )
        self.write_workflow(
            '  fuzz:\n    name: parser fuzz targets\n    runs-on: ubuntu-24.04\n    steps:\n'
            '      - uses: actions/checkout@' + '0' * 40 + ' # v7.0.1\n'
            '        with:\n          persist-credentials: false\n' + runs,
            name='fuzz.yml',
        )

    def write_minimal_fuzz_inventory(self) -> None:
        """One agreeing target so `main()` can be exercised for other checks."""
        self.write_fuzz(['ingest_cue'], ['ingest_cue'], ['ingest_cue'])


class DatabaseSuiteCoverageTests(CiHardeningTestCase):
    def test_current_repository_runs_every_database_backed_suite(self):
        self.gate.ROOT = SCRIPTS.parent
        self.gate.WORKFLOWS = SCRIPTS.parent / '.github/workflows'
        self.assertEqual(self.gate.check_ci_database_suites(), [])
        inventory = self.gate.database_backed_suites((SCRIPTS.parent / self.gate.API_GATE).read_text(encoding='utf-8'))
        self.assertIn('drop_janitor', inventory)
        self.assertIn('dynamic_playlists', inventory)
        self.assertIn('auth_failure_recovery', inventory)

    def test_every_suite_run_with_a_database_passes(self):
        self.write_gate(['database', 'drop_janitor'])
        self.write_workflow(suite_job('database', ['database', 'drop_janitor'], database=True))
        self.assertEqual(self.gate.check_ci_database_suites(), [])

    def test_a_missing_suite_is_reported_by_name(self):
        self.write_gate(['database', 'drop_janitor'])
        self.write_workflow(suite_job('database', ['database'], database=True))
        problems = self.gate.check_ci_database_suites()
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("'drop_janitor'", problems[0])
        self.assertIn('cargo nextest run --test drop_janitor', problems[0])
        self.assertIn('ADR-0075 C07', problems[0])

    def test_a_suite_run_without_a_database_does_not_count(self):
        self.write_gate(['database', 'drop_janitor'])
        self.write_workflow(suite_job('database', ['database', 'drop_janitor'], database=False))
        problems = self.gate.check_ci_database_suites()
        self.assertEqual(len(problems), 2, problems)

    def test_a_suite_run_in_a_different_job_without_a_database_does_not_count(self):
        self.write_gate(['database', 'drop_janitor'])
        jobs = suite_job('database', ['database'], database=True) + suite_job('extra', ['drop_janitor'], database=False)
        self.write_workflow(jobs)
        problems = self.gate.check_ci_database_suites()
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("'drop_janitor'", problems[0])

    def test_the_full_gate_with_a_database_covers_every_suite(self):
        self.write_gate(['database', 'drop_janitor', 'soak'])
        step = '      - name: Full precheck gate\n        run: python3 scripts/do-prechecks.py --ci\n'
        self.write_workflow(suite_job('verify', [], database=True, extra_steps=step))
        self.assertEqual(self.gate.check_ci_database_suites(), [])

    def test_a_reduced_gate_invocation_does_not_count_even_with_a_database(self):
        self.write_gate(['database', 'drop_janitor'])
        step = '      - name: partial\n        run: python3 scripts/do-prechecks.py --only fmt\n'
        self.write_workflow(suite_job('verify', [], database=True, extra_steps=step))
        problems = self.gate.check_ci_database_suites()
        self.assertEqual(len(problems), 2, problems)

    def test_an_unreadable_inventory_fails_closed(self):
        self.write_gate(['database'], readable=False)
        self.write_workflow(suite_job('database', ['database'], database=True))
        problems = self.gate.check_ci_database_suites()
        self.assertEqual(len(problems), 1, problems)
        self.assertIn('could not be read', problems[0])

    def test_a_per_step_database_url_does_not_count_for_the_job(self):
        self.write_gate(['database', 'drop_janitor'])
        jobs = suite_job('database', ['database'], database=False).replace('      - name: drop_janitor\n', '') + (
            '      - name: drop_janitor\n'
            '        run: cargo nextest run --test drop_janitor\n'
            '        env:\n'
            '          MELODEE_TEST_DATABASE_URL: postgres://u:p@localhost:5432/db\n'
        )
        self.write_workflow(jobs)
        problems = self.gate.check_ci_database_suites()
        self.assertEqual(
            [problem.split('suite ')[1].split(' ')[0] for problem in problems], ["'database'", "'drop_janitor'"]
        )


class FuzzInventoryTests(CiHardeningTestCase):
    """Target files, manifest [[bin]] entries and workflow runs must agree."""

    def test_current_repository_inventory_agrees(self):
        self.gate.ROOT = SCRIPTS.parent
        self.gate.WORKFLOWS = SCRIPTS.parent / '.github/workflows'
        targets, declared, run = self.gate.fuzz_inventory()
        self.assertGreaterEqual(len(targets), 11)
        self.assertEqual(targets, declared)
        self.assertEqual(targets, run)
        self.assertEqual(self.gate.check_ci_fuzz_targets(), [])

    def test_agreeing_inventory_passes(self):
        self.write_fuzz(['ingest_cue', 'mql_query'], ['ingest_cue', 'mql_query'], ['ingest_cue', 'mql_query'])
        self.assertEqual(self.gate.check_ci_fuzz_targets(), [])

    def test_a_target_without_a_manifest_entry_is_reported(self):
        self.write_fuzz(['ingest_cue', 'mql_query'], ['ingest_cue'], ['ingest_cue', 'mql_query'])
        problems = self.gate.check_ci_fuzz_targets()
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("no [[bin]] for fuzz target 'mql_query'", problems[0])

    def test_a_manifest_entry_without_a_file_is_reported(self):
        self.write_fuzz(['ingest_cue'], ['ingest_cue', 'ghost'], ['ingest_cue'])
        problems = self.gate.check_ci_fuzz_targets()
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("declares fuzz target 'ghost' without", problems[0])

    def test_a_target_never_run_by_the_workflow_is_reported(self):
        self.write_fuzz(['ingest_cue', 'mql_query'], ['ingest_cue', 'mql_query'], ['ingest_cue'])
        problems = self.gate.check_ci_fuzz_targets()
        self.assertEqual(len(problems), 1, problems)
        self.assertIn('fuzz_targets/mql_query.rs is never run by a workflow', problems[0])

    def test_a_workflow_run_without_a_target_is_reported(self):
        self.write_fuzz(['ingest_cue'], ['ingest_cue'], ['ingest_cue', 'removed'])
        problems = self.gate.check_ci_fuzz_targets()
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("runs fuzz target 'removed' but", problems[0])

    def test_no_targets_at_all_fails_closed(self):
        self.write_fuzz([], [], [])
        problems = self.gate.check_ci_fuzz_targets()
        self.assertEqual(len(problems), 1, problems)
        self.assertIn('declares no fuzz target', problems[0])


class ActionPinTests(CiHardeningTestCase):
    """A sub-action pinned by full SHA is as immutable as a plain action."""

    def write_workflow_text(self, lines: list[str]) -> None:
        self.root.joinpath(".github/workflows/pins.yml").write_text("\n".join(lines) + "\n", encoding="utf-8")

    def test_a_sha_pinned_sub_action_passes(self):
        self.write_workflow_text([
            "      - uses: github/codeql-action/init@536ab0cf61cdc964bbc218ac93b5274e7c297b2c # v4.39.7",
            "      - uses: github/codeql-action/analyze@536ab0cf61cdc964bbc218ac93b5274e7c297b2c # v4.39.7",
            "      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1",
        ])
        self.assertEqual(self.gate.check_action_pins(), [])

    def test_a_mutable_sub_action_reference_fails(self):
        self.write_workflow_text(["      - uses: github/codeql-action/init@v4"])
        problems = self.gate.check_action_pins()
        self.assertEqual(len(problems), 1)
        self.assertIn("mutable action reference", problems[0])

    def test_a_sub_action_pin_without_a_version_comment_fails(self):
        self.write_workflow_text(["      - uses: github/codeql-action/init@536ab0cf61cdc964bbc218ac93b5274e7c297b2c"])
        self.assertEqual(len(self.gate.check_action_pins()), 1)

    def test_a_local_composite_action_is_not_checked(self):
        self.write_workflow_text(["      - uses: ./.github/actions/local"])
        self.assertEqual(self.gate.check_action_pins(), [])


class JobBlockTests(CiHardeningTestCase):
    def test_jobs_are_split_on_their_own_keys_not_on_nested_sections(self):
        lines = WORKFLOW_TEMPLATE.format(
            jobs=suite_job('database', ['database'], database=True) + suite_job('release-build', [], database=False)
        ).splitlines()
        blocks = self.gate.job_blocks(lines)
        self.assertEqual([name for name, _body in blocks], ['database', 'release-build'])
        body = dict(blocks)['database']
        self.assertTrue(any(self.gate.JOB_DATABASE_URL_RE.match(line) for line in body))
        self.assertFalse(any(self.gate.JOB_DATABASE_URL_RE.match(line) for line in dict(blocks)['release-build']))

    def test_content_before_jobs_is_not_a_job(self):
        lines = WORKFLOW_TEMPLATE.format(jobs=suite_job('only', [], database=False)).splitlines()
        self.assertEqual([name for name, _body in self.gate.job_blocks(lines)], ['only'])


class ExistingCheckTests(CiHardeningTestCase):
    def test_current_repository_passes_the_existing_checks(self):
        self.gate.ROOT = SCRIPTS.parent
        self.gate.WORKFLOWS = SCRIPTS.parent / '.github/workflows'
        self.assertEqual(self.gate.check_action_pins(), [])
        self.assertEqual(self.gate.check_checkout_credentials(), [])
        self.assertEqual(self.gate.check_permissions(), [])
        self.assertEqual(self.gate.check_ci_database(), [])

    def test_main_fails_when_a_suite_is_missing(self):
        self.write_lock_and_compose()
        self.write_minimal_fuzz_inventory()
        self.write_gate(['database'])
        self.write_workflow(suite_job('database', [], database=True))
        self.assertNotEqual(self.gate.main(), 0)

    def test_main_passes_when_every_suite_runs(self):
        self.write_lock_and_compose()
        self.write_minimal_fuzz_inventory()
        self.write_gate(['database'])
        write_minimal_release_topology(self.root)
        api_workflow = WORKFLOW_TEMPLATE.format(jobs=suite_job('database', ['database'], database=True))
        api_workflow = api_workflow.replace(
            'on:\n  push:\n    branches: [main]\n',
            'on:\n  workflow_call:\n  workflow_dispatch:\n',
        )
        self.root.joinpath('.github/workflows/api.yml').write_text(api_workflow, encoding='utf-8')
        self.assertEqual(self.gate.main(), 0)


if __name__ == '__main__':
    unittest.main()


class ReleaseVerificationTopologyTests(CiHardeningTestCase):
    """ADR-0092 topology: aggregate PR gate, reusable components, trusted main verifier."""

    def test_current_repository_topology_passes(self):
        self.gate.ROOT = SCRIPTS.parent
        self.gate.WORKFLOWS = SCRIPTS.parent / '.github/workflows'
        self.assertEqual(self.gate.check_release_verification_topology(), [])

    def write_topology(self, *, pr_extra='', verify_extra='', component_trigger='  workflow_call:\n'):
        reusable = ('api', 'admin-ui', 'auth-ui', 'cli', 'distribution', 'website-verify')
        for name in reusable:
            self.root.joinpath('.github/workflows', f'{name}.yml').write_text(
                f'name: {name}\non:\n{component_trigger}  workflow_dispatch:\n'
                'permissions:\n  contents: read\njobs:\n  check:\n    runs-on: ubuntu-24.04\n    steps: []\n',
                encoding='utf-8',
            )
        pr_tokens = ''.join(
            f'      - run: echo {token}\n'
            for token in (
                'scripts/ci_scope.py --tree-sha x --github-output y',
                './.github/workflows/api.yml', './.github/workflows/admin-ui.yml',
                './.github/workflows/auth-ui.yml', './.github/workflows/cli.yml',
                './.github/workflows/distribution.yml', './.github/workflows/website-verify.yml',
            )
        )
        self.root.joinpath('.github/workflows/pr-gate.yml').write_text(
            'name: PR gate\non:\n  pull_request:\npermissions:\n  contents: read\njobs:\n'
            '  scope:\n    runs-on: ubuntu-24.04\n    steps:\n' + pr_tokens + pr_extra,
            encoding='utf-8',
        )
        verify_tokens = ''.join(
            f'      - run: echo {token}\n'
            for token in (
                'scripts/verify_verified_tree.py',
                './.github/workflows/api.yml', './.github/workflows/admin-ui.yml',
                './.github/workflows/auth-ui.yml', './.github/workflows/cli.yml',
                './.github/workflows/distribution.yml', './.github/workflows/website-verify.yml',
            )
        )
        self.root.joinpath('.github/workflows/verify-main-tree.yml').write_text(
            'name: Verify main tree\non:\n  push:\n    branches: [main]\n'
            'permissions:\n  contents: read\njobs:\n  verify:\n    runs-on: ubuntu-24.04\n'
            '    steps:\n' + verify_tokens + verify_extra,
            encoding='utf-8',
        )
        self.root.joinpath('.github/workflows/website.yml').write_text(
            'name: Website\non:\n  push:\n    branches: [main]\n'
            'permissions:\n  contents: read\njobs:\n  verify:\n    runs-on: ubuntu-24.04\n    steps: []\n',
            encoding='utf-8',
        )
        self.root.joinpath('.github/workflows/analysis.yml').write_text(
            'name: analysis\non:\n  pull_request:\n'
            'permissions:\n  contents: read\njobs:\n  analyze:\n    runs-on: ubuntu-24.04\n    steps: []\n',
            encoding='utf-8',
        )

    def test_minimal_topology_passes(self):
        self.write_topology()
        self.assertEqual(self.gate.check_release_verification_topology(), [])

    def test_missing_required_workflow_fails(self):
        self.write_topology()
        self.root.joinpath('.github/workflows/verify-main-tree.yml').unlink()
        problems = self.gate.check_release_verification_topology()
        self.assertTrue(any('verify-main-tree.yml' in problem for problem in problems))

    def test_component_workflow_direct_pull_request_trigger_fails(self):
        self.write_topology()
        self.root.joinpath('.github/workflows/api.yml').write_text(
            'name: api\non:\n  workflow_call:\n  pull_request:\n'
            'permissions:\n  contents: read\njobs:\n  x:\n    runs-on: ubuntu-24.04\n    steps: []\n',
            encoding='utf-8',
        )
        problems = self.gate.check_release_verification_topology()
        self.assertTrue(any('must not trigger pull_request directly' in problem for problem in problems))

    def test_pr_gate_must_call_classifier_and_reusable_components(self):
        self.write_topology()
        text = self.root.joinpath('.github/workflows/pr-gate.yml').read_text()
        self.root.joinpath('.github/workflows/pr-gate.yml').write_text(
            text.replace('./.github/workflows/cli.yml', 'echo removed'), encoding='utf-8'
        )
        problems = self.gate.check_release_verification_topology()
        self.assertTrue(any('./.github/workflows/cli.yml' in problem for problem in problems))
