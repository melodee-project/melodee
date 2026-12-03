#!/usr/bin/env python3
"""DATA-11 exact-byte reimport activity probe.

Runs the real ingestion pipeline for the required exact-byte, conflict, retag
and modification scenarios against a disposable PostgreSQL cluster and a
disposable storage volume. A logging ``ffmpeg``/``ffprobe``/``fpcalc`` shim on
PATH records every child process, so the application's own work counters are
cross-checked against real operating-system subprocess activity rather than
inferred from a passing test.

The pipeline reports metadata probes, audio decodes, normalizations,
fingerprints, content hashes, publications and reuse decisions per scenario.
Nothing here touches an owner installation: the database name starts with
``melodee_test`` and media is synthesised by the test itself.

    python3 scripts/reimport_probe.py

Writes ``design/evidence/data11-reimport-activity.json`` and prints a summary.
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
API = ROOT / 'api'
TOOLS = ('ffmpeg', 'ffprobe', 'fpcalc')

EXACT_SCENARIOS = {
    'equivalent_exact_byte_reimport',
    'subsequent_equivalent_reimport',
}


class ProbeError(Exception):
    pass


def free_port() -> int:
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        return sock.getsockname()[1]


def run(command: list[str], **kwargs) -> subprocess.CompletedProcess:
    result = subprocess.run(command, capture_output=True, text=True, **kwargs)
    return result


def require(command: str) -> str:
    path = shutil.which(command)
    if not path:
        raise ProbeError(f'required command not found: {command}')
    return path


def write_shims(directory: Path) -> dict[str, str]:
    real = {tool: require(tool) for tool in TOOLS}
    directory.mkdir(parents=True, exist_ok=True)
    for tool, target in real.items():
        script = directory / tool
        script.write_text(
            '#!/usr/bin/env bash\n'
            'scenario="$(cat "${MELODEE_SCENARIO_FILE:-/dev/null}" 2>/dev/null || echo unknown)"\n'
            'printf \'%s\\t%s\\t%s\\n\' "$scenario" "$(basename "$0")" "$*" '
            '>> "${MELODEE_TOOL_LOG:?}"\n'
            f'exec {target} "$@"\n',
            encoding='utf-8',
        )
        script.chmod(0o755)
    return real


def classify(tool: str, argv: list[str]) -> str:
    if tool == 'ffprobe':
        return 'metadata_probe'
    if tool == 'fpcalc':
        return 'fingerprint_version' if '-version' in argv else 'fingerprint_capture'
    if tool == 'ffmpeg':
        if '-f' in argv and argv[argv.index('-f') + 1] == 'null':
            return 'audio_decode'
        if 'libmp3lame' in argv:
            return 'normalization'
        return 'other_ffmpeg'
    return 'other'


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        '--report',
        default=str(ROOT / 'design' / 'evidence' / 'data11-reimport-activity.json'),
    )
    parser.add_argument('--keep', action='store_true', help='keep the disposable workspace')
    args = parser.parse_args()

    for command in ('initdb', 'pg_ctl', 'createdb', 'psql', 'cargo'):
        require(command)

    workdir = Path(tempfile.mkdtemp(prefix='melodee-reimport-probe.'))
    pgdata = workdir / 'pg'
    socket_dir = workdir / 'socket'
    shim_dir = workdir / 'bin'
    tool_log = workdir / 'tools.tsv'
    scenario_file = workdir / 'scenario.txt'
    socket_dir.mkdir()
    scenario_file.write_text('setup', encoding='utf-8')
    tool_log.write_text('', encoding='utf-8')
    write_shims(shim_dir)

    port = free_port()
    database = 'melodee_test_reimport'
    env = dict(os.environ)
    env['PATH'] = f'{shim_dir}:{env["PATH"]}'
    env['MELODEE_TOOL_LOG'] = str(tool_log)
    env['MELODEE_SCENARIO_FILE'] = str(scenario_file)
    env['CARGO_TARGET_DIR'] = str(API / 'target')
    env.pop('MELODEE_TEST_DATABASE_URL', None)

    try:
        run(['initdb', '-D', str(pgdata), '-A', 'trust', '-U', 'melodee', '--no-sync'], check=True)
        run(
            [
                'pg_ctl',
                '-D',
                str(pgdata),
                '-w',
                '-l',
                str(workdir / 'pg.log'),
                '-o',
                f"-k {socket_dir} -p {port} -c listen_addresses='' -c fsync=off",
                'start',
            ],
            check=True,
        )
        run(
            ['createdb', '-h', str(socket_dir), '-p', str(port), '-U', 'melodee', database],
            check=True,
        )
        env['MELODEE_TEST_DATABASE_URL'] = f'postgres://melodee@127.0.0.1:{port}/{database}?host={socket_dir}'

        compile_started = dt.datetime.now(dt.UTC)
        result = run(
            [
                'cargo',
                'test',
                '--locked',
                '--test',
                'ingest',
                'exact_byte_reimport_activity_report',
                '--',
                '--ignored',
                '--nocapture',
                '--test-threads=1',
            ],
            cwd=str(API),
            env=env,
            timeout=3600,
        )
        elapsed = (dt.datetime.now(dt.UTC) - compile_started).total_seconds()
        output = result.stdout + result.stderr
        if result.returncode != 0:
            print(output[-8000:], file=sys.stderr)
            raise ProbeError(f'activity test failed with exit {result.returncode}')
        marker = 'MELODEE_WORK_REPORT_BEGIN'
        end = 'MELODEE_WORK_REPORT_END'
        if marker not in output or end not in output:
            print(output[-8000:], file=sys.stderr)
            raise ProbeError('activity test did not emit its work report')
        document = json.loads(output.split(marker, 1)[1].split(end, 1)[0])

        invocations: list[dict] = []
        for line in tool_log.read_text(encoding='utf-8').splitlines():
            if not line.strip():
                continue
            scenario, tool, argv_text = line.split('\t', 2)
            argv = argv_text.split()
            invocations.append(
                {
                    'scenario': scenario,
                    'tool': tool,
                    'class': classify(tool, argv),
                    'argv': argv_text,
                }
            )
        by_scenario: dict[str, Counter] = defaultdict(Counter)
        for invocation in invocations:
            by_scenario[invocation['scenario']][invocation['class']] += 1

        failures: list[str] = []
        for scenario in document['scenarios']:
            name = scenario['scenario']
            work = scenario['work']
            observed = by_scenario.get(name, Counter())
            scenario['childProcesses'] = dict(sorted(observed.items()))
            # The application's own counters must agree with real child processes.
            if work['mediaProbes'] != observed.get('metadata_probe', 0):
                failures.append(
                    f'{name}: mediaProbes {work["mediaProbes"]} != ffprobe calls {observed.get("metadata_probe", 0)}'
                )
            if work['fullDecodes'] != observed.get('audio_decode', 0):
                failures.append(
                    f'{name}: fullDecodes {work["fullDecodes"]} != '
                    f'ffmpeg decode calls {observed.get("audio_decode", 0)}'
                )
            if work['fingerprintOperations'] > (
                observed.get('fingerprint_capture', 0) + observed.get('fingerprint_version', 0)
            ):
                failures.append(f'{name}: fingerprint counter exceeds fpcalc calls')
            if observed.get('normalization', 0) != 0:
                failures.append(f'{name}: unexpected normalization for preserved MP3 bytes')
            if work['hashOperations'] < 1:
                failures.append(f'{name}: source bytes were not hashed')
            if scenario.get('sourceByteSize') and work['bytesHashed'] != scenario['sourceByteSize']:
                failures.append(
                    f'{name}: hashed {work["bytesHashed"]} bytes but source is {scenario["sourceByteSize"]} bytes'
                )
            if name in EXACT_SCENARIOS:
                if work['fullDecodes'] != 0 or observed.get('audio_decode', 0) != 0:
                    failures.append(f'{name}: exact bytes were decoded again')
                if work['publications'] != 0:
                    failures.append(f'{name}: exact bytes were published again')
                if work['exactReuseDecisions'] != 1:
                    failures.append(f'{name}: no exact-reuse decision recorded')
                if work['fingerprintOperations'] != 0:
                    failures.append(f'{name}: exact bytes were fingerprinted again')
            if name == 'initial_ingestion':
                if work['fullDecodes'] < 1 or work['publications'] != 1:
                    failures.append(f'{name}: initial bytes were not fully verified and published')
            if name == 'shared_byte_conflict':
                if work['conflictReviews'] != 1 or work['publications'] != 0:
                    failures.append(f'{name}: conflict was not routed to review without publication')
            if name == 'approved_conflict_resolution':
                if scenario['effects']['assetsCreated'] != 1:
                    failures.append(f'{name}: resolved conflict did not create a distinct asset row')
                if work['publications'] != 0:
                    failures.append(f'{name}: resolved conflict rewrote the shared physical object')
            if name in {'retagged_media', 'modified_media'}:
                if work['fullDecodes'] < 1 or work['publications'] != 1:
                    failures.append(f'{name}: changed bytes were not fully verified and published')

        report = {
            'schema': 'melodee-data11-reimport-activity/1',
            'generatedAt': dt.datetime.now(dt.UTC).isoformat(),
            'candidate': run(['git', '-C', str(ROOT), 'rev-parse', 'HEAD'], check=True).stdout.strip(),
            'disposableDatabase': database,
            'fixture': 'synthetic sine-tone MP3 generated inside the disposable test',
            'environment': {
                'ffmpeg': run(['ffmpeg', '-version'], check=True).stdout.splitlines()[0],
                'ffprobe': run(['ffprobe', '-version'], check=True).stdout.splitlines()[0],
                'fpcalc': run(['fpcalc', '-version'], check=True).stdout.strip(),
                'testElapsedSeconds': round(elapsed, 1),
            },
            'assertions': {'failures': failures, 'result': 'PASS' if not failures else 'FAIL'},
            'trackCount': document['trackCount'],
            'assetRows': document['assetRows'],
            'sharedObject': document['sharedObject'],
            'verifiedObjects': document['verifiedObjects'],
            'scenarios': document['scenarios'],
            'childProcessProof': invocations,
        }
        report_path = Path(args.report)
        report_path.parent.mkdir(parents=True, exist_ok=True)
        report_path.write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8')

        for scenario in document['scenarios']:
            work = scenario['work']
            print(
                f'{scenario["scenario"]:36} decode={work["fullDecodes"]} '
                f'skip={work["decodeSkips"]} norm={by_scenario[scenario["scenario"]].get("normalization", 0)} '
                f'probe={work["mediaProbes"]} fp={work["fingerprintOperations"]} '
                f'hash={work["hashOperations"]} publish={work["publications"]} '
                f'reuse={work["exactReuseDecisions"]} conflict={work["conflictReviews"]}'
            )
        print(json.dumps(report['assertions']))
        print(f'report: {report_path}')
        return 0 if not failures else 1
    finally:
        subprocess.run(
            ['pg_ctl', '-D', str(pgdata), '-m', 'immediate', 'stop'],
            capture_output=True,
            check=False,
        )
        if args.keep:
            print(f'workspace retained at {workdir}')
        else:
            shutil.rmtree(workdir, ignore_errors=True)


if __name__ == '__main__':
    try:
        sys.exit(main())
    except ProbeError as error:
        print(f'reimport probe: {error}', file=sys.stderr)
        sys.exit(2)
