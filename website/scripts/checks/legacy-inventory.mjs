import fs from 'node:fs';
import path from 'node:path';
import {site, readJson, sha256, routePath, validateRedirects} from '../lib.mjs';

const ARCHIVE = path.join(site, 'static/legacy/archive');
const SOURCE = path.join(site, 'legacy/source.json');
const INVENTORY = path.join(site, 'legacy/url-inventory.json');
const REDIRECTS = path.join(site, 'legacy/redirects.json');
const PROVENANCE = path.join(site, 'legacy/archive-provenance.json');

function walk(directory) {
  if (!fs.existsSync(directory)) return [];
  const files = [];
  for (const entry of fs.readdirSync(directory, {withFileTypes: true})) {
    const absolute = path.join(directory, entry.name);
    if (entry.isDirectory()) files.push(...walk(absolute));
    else if (entry.isFile()) files.push(absolute);
  }
  return files.sort();
}

function archiveFile(route) {
  routePath(route);
  if (route.endsWith('/')) return path.join(ARCHIVE, route.replace(/^\/legacy\/archive\//, '').replace(/^\//, ''), 'index.html');
  return path.join(ARCHIVE, route.replace(/^\/legacy\/archive\//, '').replace(/^\//, ''));
}

export function validateLegacyInventory({siteDir = site} = {}) {
  const problems = [];
  for (const [file, label] of [[SOURCE, 'legacy/source.json'], [INVENTORY, 'legacy/url-inventory.json'], [REDIRECTS, 'legacy/redirects.json'], [PROVENANCE, 'legacy/archive-provenance.json']]) {
    if (!fs.existsSync(file)) problems.push(`${label} is missing`);
  }
  if (problems.length) return {problems, entries: 0, redirects: 0, exceptions: 0, files: 0};
  const source = readJson(SOURCE);
  const inventory = readJson(INVENTORY);
  const redirects = readJson(REDIRECTS);
  const provenance = readJson(PROVENANCE);
  const commit = source.sourceCommit;
  if (!/^[a-f0-9]{40}$/.test(commit ?? '')) problems.push('legacy source commit is not an exact 40-character revision');
  if (inventory.schema !== 1 || inventory.status !== 'reviewed' || inventory.inventoryReviewed !== true) problems.push('legacy URL inventory is not a reviewed schema-1 inventory');
  if (inventory.sourceCommit !== commit) problems.push('URL inventory source commit does not match legacy/source.json');
  if (redirects.legacySourceCommit !== commit) problems.push('redirect map source commit does not match legacy/source.json');
  if (provenance.sourceCommit !== commit) problems.push('archive provenance source commit does not match legacy/source.json');
  if (provenance.repository !== 'melodee-project/melodee-net') problems.push('archive provenance repository is not melodee-net');
  for (const field of ['sitemap', 'entries', 'exceptions', 'normalization', 'reviewScope']) {
    if (inventory[field] === undefined) problems.push(`URL inventory is missing ${field}`);
  }
  if (!Array.isArray(source.sitemap?.urls) || source.sitemap.urls.length === 0) problems.push('recorded sitemap URL inventory is empty');
  if (source.sitemap?.fetchedCount !== source.sitemap?.urls?.length) problems.push('recorded sitemap count does not match its URL list');
  if (!Array.isArray(inventory.entries) || inventory.entries.length === 0) problems.push('URL inventory has no entries');
  if (!Array.isArray(inventory.exceptions)) problems.push('URL inventory exceptions are missing');
  if (!Array.isArray(provenance.files) || provenance.files.length === 0) problems.push('archive provenance has no file hashes');

  const seen = new Set();
  const covered = new Set();
  const redirectEntries = [];
  for (const entry of inventory.entries ?? []) {
    try {
      routePath(entry.from);
      routePath(entry.to);
    } catch (error) {
      problems.push(`unsafe inventory route: ${error.message}`);
      continue;
    }
    if (seen.has(entry.from)) problems.push(`duplicate inventory source: ${entry.from}`);
    seen.add(entry.from);
    covered.add(entry.from);
    if (entry.from === '/' || entry.from.startsWith('/legacy/')) problems.push(`reserved inventory source: ${entry.from}`);
    if (!String(entry.to).startsWith('/legacy/archive/')) problems.push(`${entry.from}: destination is not the reviewed legacy archive (${entry.to})`);
    if (!['redirect', 'copy'].includes(entry.action)) problems.push(`${entry.from}: unknown inventory action ${entry.action}`);
    const destination = archiveFile(entry.to);
    if (!fs.existsSync(destination) || !fs.statSync(destination).isFile()) problems.push(`${entry.from}: destination does not exist (${entry.to})`);
    if (entry.action === 'copy') {
      if (!path.posix.extname(entry.from)) problems.push(`${entry.from}: copied file source has no file extension`);
      if (entry.from === '/' || entry.from.endsWith('/')) problems.push(`${entry.from}: copied file source cannot be a directory route`);
    }
    if (entry.action === 'redirect') {
      if (!entry.from.endsWith('/')) problems.push(`${entry.from}: archived page redirect source must use a trailing slash`);
      if (!entry.to.endsWith('/')) problems.push(`${entry.from}: archived page destination must use a trailing slash`);
      redirectEntries.push({from: entry.from, to: entry.to});
    }
  }
  for (const exception of inventory.exceptions ?? []) {
    try { routePath(exception.from); } catch (error) { problems.push(`unsafe exception route: ${error.message}`); continue; }
    if (covered.has(exception.from)) problems.push(`exception duplicates an inventory decision: ${exception.from}`);
    covered.add(exception.from);
    if (!exception.reason || typeof exception.reason !== 'string') problems.push(`${exception.from}: exception has no reason`);
    if (exception.archivePath) {
      const candidate = exception.archivePath.replace(/^\/legacy\/archive\//, '').replace(/^\//, '');
      if (!candidate.includes(' ') && !fs.existsSync(path.join(ARCHIVE, candidate))) problems.push(`${exception.from}: documented archive path is missing (${exception.archivePath})`);
    }
  }
  const sitemapPaths = (source.sitemap?.urls ?? []).map(url => url.replace(source.publicOrigin, ''));
  const uncovered = sitemapPaths.filter(url => !covered.has(url));
  if (uncovered.length) problems.push(`recorded sitemap URLs have no reviewed destination: ${uncovered.join(', ')}`);
  if (!validateRedirects(redirects)) problems.push('redirect map is not reviewed');
  if (redirects.entries.length !== redirectEntries.length) problems.push(`redirect map has ${redirects.entries.length} entries but the inventory has ${redirectEntries.length}`);
  const expected = new Map(redirectEntries.map(entry => [entry.from, entry.to]));
  for (const entry of redirects.entries ?? []) {
    if (entry.from === '/' || entry.from.startsWith('/legacy/')) problems.push(`invalid redirect source: ${entry.from}`);
    if (expected.get(entry.from) !== entry.to) problems.push(`redirect is not present in the reviewed inventory: ${entry.from}`);
  }

  const actual = new Map();
  for (const file of walk(ARCHIVE)) {
    const relative = path.relative(ARCHIVE, file).split(path.sep).join('/');
    actual.set(relative, sha256(fs.readFileSync(file)));
  }
  if (!actual.has('index.html')) problems.push('legacy archive has no index.html');
  for (const file of provenance.files ?? []) {
    if (!actual.has(file.path)) problems.push(`archive provenance references a missing file: ${file.path}`);
    else if (actual.get(file.path) !== file.sha256) problems.push(`archive provenance hash mismatch: ${file.path}`);
  }
  for (const file of actual.keys()) {
    if (!(provenance.files ?? []).some(entry => entry.path === file)) problems.push(`archive file is not in the provenance manifest: ${file}`);
  }
  if (provenance.totals?.files !== (provenance.files ?? []).length) problems.push('archive provenance total does not match its file list');
  for (const removed of ['Gemfile', 'Gemfile.lock', 'CNAME', 'sitemap.xml', '_config.yml']) {
    if (fs.existsSync(path.join(ARCHIVE, removed))) problems.push(`archive still contains build-only file: ${removed}`);
  }
  for (const file of actual.keys()) {
    if (!file.endsWith('.html')) continue;
    const html = fs.readFileSync(path.join(ARCHIVE, file), 'utf8');
    if (!html.includes('data-melodee-legacy-archive="1"')) problems.push(`archived HTML has no legacy archive banner: ${file}`);
    if (!/name="robots" content="noindex, follow"/i.test(html)) problems.push(`archived HTML is not marked noindex: ${file}`);
    if (/<script[^>]+(?:cdn\.jsdelivr|cdnjs\.cloudflare|stackpath\.bootstrapcdn)/i.test(html)) problems.push(`archived HTML still loads an external CDN script: ${file}`);
    if (/https:\/\/github\.com\/melodee-project\/melodee(?:["'/\s]|$)/.test(html)) problems.push(`archived HTML still references the reused repository name: ${file}`);
    if (/\b(?:href|src)="\/[^"]*"/.test(html)) problems.push(`archived HTML has a root-absolute internal link: ${file}`);
  }
  for (const page of ['installing/index.html', 'quickstart/index.html', 'upgrade/index.html', 'homelab/index.html']) {
    if (!actual.has(page)) problems.push(`missing expected archived installation page: ${page}`);
    else if (!fs.readFileSync(path.join(ARCHIVE, page), 'utf8').includes('Archived .NET installation instructions')) problems.push(`archived installation page lacks the legacy-only warning: ${page}`);
  }
  return {
    problems,
    entries: inventory.entries?.length ?? 0,
    redirects: redirects.entries?.length ?? 0,
    exceptions: inventory.exceptions?.length ?? 0,
    files: actual.size,
    sourceCommit: commit,
  };
}
