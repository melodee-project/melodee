import fs from 'node:fs';
import path from 'node:path';
import {spawnSync} from 'node:child_process';
import {site, repo, readJson} from '../lib.mjs';

// These are the only overrides permitted by the committed security policy.
// Keep this object in sync with website/DEPENDENCY-SECURITY.md and the tests.
export const REQUIRED_OVERRIDES = Object.freeze({
  'css-what': '8.1.0',
  domutils: '4.1.2',
  htmlparser2: '12.0.0',
  'serialize-javascript': '7.1.4',
  tinypool: '2.1.2',
  uuid: '11.1.1',
  'websocket-driver': '0.8.3',
  parse5: '8.1.1',
});
export const ALLOWED_INSTALL_SCRIPTS = new Set(['core-js', 'fsevents']);

export function versionParts(value) {
  const match = /^(\d+)\.(\d+)\.(\d+)/.exec(String(value ?? ''));
  return match ? match.slice(1).map(Number) : null;
}

export function versionAtLeast(actual, minimum) {
  const a = versionParts(actual);
  const b = versionParts(minimum);
  if (!a || !b) return false;
  for (let i = 0; i < 3; i += 1) {
    if (a[i] !== b[i]) return a[i] > b[i];
  }
  return true;
}

export function satisfiesEngines(version, range) {
  // The project only uses simple ">=N <M" engine ranges; reject anything else
  // rather than pretending an unsupported range passed.
  const match = /^\s*>=\s*(\d+)(?:\.\d+){0,2}\s+<\s*(\d+)(?:\.\d+){0,2}\s*$/.exec(range ?? '');
  if (!match) return false;
  const major = versionParts(version)?.[0];
  return major !== undefined && major >= Number(match[1]) && major < Number(match[2]);
}

function packageName(packagePath) {
  return packagePath.split('node_modules/').pop();
}

export function checkDependencies({siteDir = site, repoDir = repo, nodeVersion = process.versions.node, npmVersion = null} = {}) {
  const problems = [];
  const packageFile = path.join(siteDir, 'package.json');
  const lockFile = path.join(siteDir, 'package-lock.json');
  if (!fs.existsSync(packageFile)) return {problems: [`missing ${packageFile}`], stats: {}};
  if (!fs.existsSync(lockFile)) return {problems: ['missing package-lock.json (npm ci requires a committed lock)'], stats: {}};
  const pkg = readJson(packageFile);
  const lock = readJson(lockFile);
  if (lock.lockfileVersion !== 3) problems.push(`unsupported lockfileVersion ${lock.lockfileVersion}; expected 3`);
  if (lock.name !== pkg.name || lock.version !== pkg.version) problems.push('package.json and package-lock.json name/version disagree');
  const root = lock.packages?.[''];
  if (!root) problems.push('package-lock.json has no root package entry');
  else {
    for (const field of ['dependencies', 'devDependencies']) {
      const expected = pkg[field] ?? {};
      const actual = root[field] ?? {};
      if (JSON.stringify(expected) !== JSON.stringify(actual)) problems.push(`${field} in package.json and package-lock.json disagree (run npm install and commit the lock)`);
    }
    if (JSON.stringify(root.engines ?? {}) !== JSON.stringify(pkg.engines ?? {})) problems.push('engines in package.json and package-lock.json disagree');
  }
  if (JSON.stringify(pkg.overrides ?? {}) !== JSON.stringify(REQUIRED_OVERRIDES)) {
    problems.push(`package.json overrides differ from the reviewed policy: ${JSON.stringify(pkg.overrides ?? {})}`);
  }
  if (!pkg.engines?.node || !satisfiesEngines(nodeVersion, pkg.engines.node)) problems.push(`Node ${nodeVersion} does not satisfy engines.node ${pkg.engines?.node ?? '(missing)'}`);
  if (pkg.engines?.npm && npmVersion && !satisfiesEngines(npmVersion, pkg.engines.npm)) problems.push(`npm ${npmVersion} does not satisfy engines.npm ${pkg.engines.npm}`);

  const packages = Object.entries(lock.packages ?? {}).filter(([name]) => name !== '');
  let installScripts = 0;
  const expectedScriptApprovals = new Set();
  for (const [name, entry] of packages) {
    if (!name.startsWith('node_modules/')) continue;
    if (entry.link) problems.push(`linked dependency is not allowed: ${name}`);
    if (!entry.resolved) problems.push(`dependency has no registry resolution: ${name}`);
    else if (!entry.resolved.startsWith('https://registry.npmjs.org/')) problems.push(`unexpected dependency source: ${name} -> ${entry.resolved}`);
    if (entry.resolved && /(?:^|\/)(?:git\+|file:|link:|https?:\/\/(?!registry\.npmjs\.org\/))/.test(entry.resolved)) problems.push(`non-registry dependency source: ${name} -> ${entry.resolved}`);
    if (entry.hasInstallScript) {
      installScripts += 1;
      const scriptPackage = packageName(name);
      if (!ALLOWED_INSTALL_SCRIPTS.has(scriptPackage)) problems.push(`unreviewed install lifecycle script: ${scriptPackage}@${entry.version}`);
      expectedScriptApprovals.add(`${scriptPackage}@${entry.version}`);
    }
  }
  const actualScriptApprovals = new Set(Object.entries(pkg.allowScripts ?? {})
    .filter(([, approved]) => approved === true).map(([key]) => key));
  if ([...expectedScriptApprovals].sort().join('\n') !== [...actualScriptApprovals].sort().join('\n')) {
    problems.push(`allowScripts approvals must exactly pin reviewed install-script packages; expected ${[...expectedScriptApprovals].sort().join(', ')}`);
  }

  const resolved = name => lock.packages?.[`node_modules/${name}`]?.version;
  for (const [name, minimum] of Object.entries(REQUIRED_OVERRIDES)) {
    const actual = resolved(name);
    if (!actual) problems.push(`required dependency ${name} is missing from the lock`);
    else if (!versionAtLeast(actual, minimum)) problems.push(`${name}@${actual} is below the reviewed secure minimum ${minimum}`);
  }

  if (repoDir && fs.existsSync(path.join(repoDir, '.git'))) {
    const tracked = spawnSync('git', ['-C', repoDir, 'ls-files', '--error-unmatch', 'website/package-lock.json'], {encoding: 'utf8'});
    if (tracked.status !== 0) problems.push('website/package-lock.json is not tracked by git');
  }

  return {
    problems,
    stats: {
      packages: packages.length,
      dependencies: Object.keys(pkg.dependencies ?? {}).length,
      devDependencies: Object.keys(pkg.devDependencies ?? {}).length,
      installScripts,
      scriptApprovals: [...actualScriptApprovals],
      overrides: pkg.overrides,
      nodeVersion,
      npmVersion,
    },
  };
}
