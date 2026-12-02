#!/usr/bin/env node
import fs from 'node:fs';
import path from 'node:path';
import {spawnSync} from 'node:child_process';
import {site} from './lib.mjs';
import {checkDependencies} from './checks/dependencies.mjs';
import {runAudit, assertAuditClean} from './checks/audit.mjs';
import {checkLicenses} from './checks/licenses.mjs';
import {scanRepo} from './checks/secrets.mjs';
import {legacyGate, canonicalProbe, canonicalMissingArchiveProbe} from './checks/legacy.mjs';
import {validateComponents} from './checks/components.mjs';
import {checkLinks} from './check-links.mjs';

const results = [];
const started = Date.now();

function record(name, detail, duration) {
  results.push({name, detail, durationMs: duration});
  console.log(`PASS ${name} (${(duration / 1000).toFixed(1)}s)${detail ? ` — ${detail}` : ''}`);
}

async function step(name, fn) {
  const start = Date.now();
  try {
    const detail = await fn();
    record(name, detail, Date.now() - start);
  } catch (error) {
    console.error(`\nFAIL ${name}: ${error.message}`);
    throw error;
  }
}

function run(label, command, args, {env = {}} = {}) {
  const result = spawnSync(command, args, {
    cwd: site,
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
    env: {...process.env, ...env},
  });
  if (result.status !== 0) {
    const tail = `${result.stdout ?? ''}\n${result.stderr ?? ''}`.trim().split('\n').slice(-40).join('\n');
    throw new Error(`${label} exited ${result.status}\n${tail}`);
  }
  return result;
}

function node(args, env) {
  return run(`node ${args.join(' ')}`, process.execPath, args, {env});
}

function npm(args, env) {
  return run(`npm ${args.join(' ')}`, 'npm', args, {env});
}

function screenshots(mode) {
  return path.join(site, '.prechecks', 'screenshots', mode);
}

let legacyReady = false;
let legacyDetail = 'pending';

async function main() {
  await step('dependency and lockfile integrity', () => {
    const npmVersion = /npm\/(\d+\.\d+\.\d+)/.exec(process.env.npm_config_user_agent ?? '')?.[1] ?? null;
    const {problems, stats} = checkDependencies({npmVersion});
    if (problems.length) throw new Error(problems.join('\n'));
    return `${stats.packages} packages, ${stats.devDependencies} dev, ${stats.installScripts} reviewed install scripts`;
  });

  await step('clean npm ci dry-run', () => {
    npm(['ci', '--dry-run', '--ignore-scripts', '--no-audit', '--no-fund']);
    return 'committed lockfile installs';
  });

  await step('npm security audit', () => {
    const report = runAudit();
    assertAuditClean(report);
    const {counts} = report;
    return `${counts.critical} critical, ${counts.high} high, ${counts.moderate} moderate, ${counts.low} low`;
  });

  await step('dependency licensing', () => {
    const report = checkLicenses();
    if (report.problems.length) throw new Error(report.problems.join('\n'));
    return `${Object.values(report.counts).reduce((a, b) => a + b, 0)} packages; ${report.usedNotices.length} notices; ${report.usedExceptions.length} metadata corrections`;
  });

  await step('secret scanning', () => {
    const report = scanRepo();
    if (report.findings.length) throw new Error(report.findings.map(f => `${f.file}:${f.line} ${f.pattern}`).join('\n'));
    return `${report.scanned} tracked text files`;
  });

  await step('legacy archive, URL inventory and canonical gate', () => {
    const gate = legacyGate();
    if (gate.problems.length) throw new Error(gate.problems.join('\n'));
    legacyReady = gate.ready;
    if (gate.ready) {
      const inventory = JSON.parse(fs.readFileSync(path.join(site, 'legacy/url-inventory.json'), 'utf8'));
      legacyDetail = `${inventory.entries.length} reviewed URLs, ${inventory.exceptions.length} documented exceptions, ${gate.data.entries.length} redirects`;
      return `archive provenance/inventory reviewed; canonical build permitted (${legacyDetail})`;
    }
    const probe = canonicalProbe();
    if (probe.status === 0) throw new Error('canonical build succeeded while the legacy archive is unreviewed');
    if (!probe.output.includes('Canonical site blocked')) throw new Error(`canonical probe failed for an unexpected reason:\n${probe.output}`);
    return 'legacy archive pending; canonical cutover correctly refused';
  });

  await step('component documentation provenance', () => {
    const report = validateComponents();
    if (report.problems.length) throw new Error(report.problems.join('\n'));
    return `${report.components} components, ${report.docs} imported pages with exact revisions and hashes`;
  });

  await step('canonical missing-archive safeguard', () => {
    canonicalMissingArchiveProbe();
    return 'canonical preparation refuses an unreviewed/missing archive';
  });

  await step('documentation preparation and unit tests', () => {
    node(['scripts/prepare.mjs']);
    const tests = fs.readdirSync(path.join(site, 'scripts')).filter(name => name.endsWith('.test.mjs')).sort();
    node(['--test', ...tests.map(name => path.join('scripts', name))]);
    return `${tests.length} test files`;
  });

  await step('production build (local)', () => {
    npm(['run', 'build'], {MELODEE_WEBSITE_MODE: 'local', DOCUSAURUS_NO_PERSISTENT_CACHE: '1'});
    return 'Docusaurus production build + output verifier';
  });

  await step('internal links and anchors (local)', () => {
    const report = checkLinks({buildDir: path.join(site, 'build'), baseUrl: '/'});
    if (report.broken.length) throw new Error(report.broken.map(x => `${x.page} -> ${x.link} (${x.reason})`).join('\n'));
    return `${report.checked} targets across ${report.files} HTML files`;
  });

  await step('browser smoke, search, Mermaid and visual checks (local)', () => {
    node(['scripts/browser-check.mjs', '--mode', 'local', '--screenshots', screenshots('local')]);
    return 'Chromium light/dark, mobile, search, Mermaid';
  });

  await step('production build (GitHub Pages preview)', () => {
    npm(['run', 'build'], {MELODEE_WEBSITE_MODE: 'preview', DOCUSAURUS_NO_PERSISTENT_CACHE: '1'});
    return 'Docusaurus production build + output verifier';
  });

  await step('internal links and anchors (preview)', () => {
    const report = checkLinks({buildDir: path.join(site, 'build'), baseUrl: '/melodee/'});
    if (report.broken.length) throw new Error(report.broken.map(x => `${x.page} -> ${x.link} (${x.reason})`).join('\n'));
    return `${report.checked} targets across ${report.files} HTML files`;
  });

  await step('browser smoke, search, Mermaid and visual checks (preview)', () => {
    node(['scripts/browser-check.mjs', '--mode', 'preview', '--screenshots', screenshots('preview')]);
    return 'base-path assets, navigation, search, Mermaid, themes';
  });

  if (legacyReady) {
    await step('production build (canonical custom domain)', () => {
      npm(['run', 'build'], {MELODEE_WEBSITE_MODE: 'canonical', DOCUSAURUS_NO_PERSISTENT_CACHE: '1'});
      return 'Docusaurus canonical production build + output verifier';
    });
    await step('internal links and anchors (canonical)', () => {
      const report = checkLinks({buildDir: path.join(site, 'build'), baseUrl: '/'});
      if (report.broken.length) throw new Error(report.broken.map(x => `${x.page} -> ${x.link} (${x.reason})`).join('\n'));
      return `${report.checked} targets across ${report.files} HTML files`;
    });
    await step('browser smoke, archive, search, Mermaid and visual checks (canonical)', () => {
      node(['scripts/browser-check.mjs', '--mode', 'canonical', '--screenshots', screenshots('canonical')]);
      return 'canonical root base, archive, search, Mermaid, themes';
    });
  }

  const reportPath = path.join(site, '.prechecks', 'report.json');
  fs.mkdirSync(path.dirname(reportPath), {recursive: true});
  fs.writeFileSync(reportPath, JSON.stringify({
    generatedAt: new Date().toISOString(),
    node: process.versions.node,
    npm: /npm\/(\d+\.\d+\.\d+)/.exec(process.env.npm_config_user_agent ?? '')?.[1] ?? null,
    results,
    totalMs: Date.now() - started,
  }, null, 2) + '\n');
  console.log(`\nPRECHECKS PASSED: ${results.length} mandatory checks in ${((Date.now() - started) / 1000).toFixed(1)}s.`);
  console.log(legacyReady
    ? 'No vulnerabilities, no unreviewed licenses/install scripts/secrets, local/preview/canonical builds verified. GitHub Actions and GitHub Pages deployment were not run.'
    : 'No vulnerabilities, no unreviewed licenses/install scripts/secrets, local/preview builds verified, canonical cutover still gated.');
}

main().catch(() => process.exit(1));
