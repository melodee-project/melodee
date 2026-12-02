import fs from 'node:fs';
import path from 'node:path';
import {execFileSync} from 'node:child_process';
import {repo} from '../lib.mjs';

const TEXT_EXTENSIONS = new Set(['.md', '.mdx', '.js', '.mjs', '.cjs', '.jsx', '.json', '.yml', '.yaml', '.css', '.html', '.txt', '.sh', '.toml', '.nvmrc', '.example']);
const BINARY_EXTENSIONS = new Set(['.png', '.jpg', '.jpeg', '.webp', '.ico', '.gif', '.woff', '.woff2', '.ttf', '.zip', '.gz', '.dump', '.pdf']);
const PATTERNS = [
  ['private-key', /-----BEGIN (?:RSA |EC |OPENSSH |DSA |PGP )?PRIVATE KEY-----/],
  ['github-token', /\b(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,})\b/],
  ['aws-access-key', /\bAKIA[0-9A-Z]{16}\b/],
  ['google-api-key', /\bAIza[0-9A-Za-z_-]{35}\b/],
  ['slack-token', /\bxox[abprs]-[A-Za-z0-9-]{10,}\b/],
  ['npm-token', /\bnpm_[A-Za-z0-9]{36}\b/],
  ['openai-key', /\bsk-[A-Za-z0-9]{32,}\b/],
  ['assigned-secret', /(?:password|secret|token|api[_-]?key)\s*[:=]\s*["'][A-Za-z0-9_+=/.-]{24,}["']/i],
];
const PLACEHOLDER = /example|placeholder|your[-_ ]|xxxx|\.\.\.|REVIEWED|FULL_|<[^>]+>|\$\{|\bchange[-_ ]?me\b/i;

export function scanText(text, file = '<text>') {
  const findings = [];
  text.split(/\r?\n/).forEach((line, index) => {
    for (const [patternName, pattern] of PATTERNS) {
      const match = pattern.exec(line);
      if (match && !PLACEHOLDER.test(match[0])) {
        findings.push({file, line: index + 1, pattern: patternName, preview: line.trim().slice(0, 120)});
      }
    }
  });
  return findings;
}

function isTextFile(file) {
  const extension = path.extname(file).toLowerCase();
  if (BINARY_EXTENSIONS.has(extension)) return false;
  if (TEXT_EXTENSIONS.has(extension)) return true;
  return ['AGENTS.md', 'README.md', 'CONTRIBUTING.md', 'SECURITY.md', 'NOTICE.md', 'VERSION', '.nvmrc'].includes(path.basename(file));
}

// The website gate scans what this site publishes or builds from: its own tree,
// the distribution docs and graphics it renders, and the component files the
// component importer reads. Component source, tests, design and evidence are
// owned and scanned by each component's own quality gate; scanning them here
// would duplicate that gate and flag reviewed synthetic test fixtures.
const COMPONENT_PUBLISHED = /^(?:api|cli|admin-ui|auth-ui)\/(?:README\.md|CHANGELOG\.md|docs\/)/;
const ROOT_PUBLISHED = new Set(['VERSION', 'versions.lock.json', 'README.md', 'AGENTS.md', 'CONTRIBUTING.md', 'SECURITY.md', 'NOTICE.md', 'LICENSE']);

export function inScope(file) {
  return (
    file.startsWith('website/') ||
    file.startsWith('docs/') ||
    file.startsWith('graphics/') ||
    COMPONENT_PUBLISHED.test(file) ||
    ROOT_PUBLISHED.has(file)
  );
}

export function scanRepo({repoDir = repo} = {}) {
  const files = execFileSync('git', ['-C', repoDir, 'ls-files', '-z'], {encoding: 'utf8'}).split('\0').filter(Boolean);
  const findings = [];
  let scanned = 0;
  for (const file of files) {
    if (!inScope(file) || !isTextFile(file)) continue;
    const absolute = path.join(repoDir, file);
    let stat;
    try { stat = fs.statSync(absolute); } catch { continue; }
    if (!stat.isFile() || stat.size > 2_000_000) continue;
    scanned += 1;
    findings.push(...scanText(fs.readFileSync(absolute, 'utf8'), file));
  }
  return {findings, scanned};
}
