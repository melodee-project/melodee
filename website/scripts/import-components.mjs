#!/usr/bin/env node
/**
 * Deterministic import of reviewed user-facing component documentation.
 *
 * The four bundled components (API, CLI, Admin UI, Auth UI) are read from this
 * repository's own component directories (api/, cli/, admin-ui/, auth-ui/)
 * relative to website/. No git command, commit requirement or network access
 * is involved.
 *
 * The external client components (melodee-android-app, meloamp) are separate
 * repositories. Their already-reviewed presentation copies and pinned
 * provenance in components/manifest.json are preserved unchanged; this script
 * never fetches them.
 *
 * Writes Docusaurus presentation copies under components/content/ and records
 * source/output SHA-256 provenance in components/manifest.json. It never imports
 * design/ or evidence/ trees and never edits component sources.
 *
 * Usage:
 *   npm run import:components
 */
import fs from 'node:fs';
import path from 'node:path';
import {site, readJson, sha256, writeJson} from './lib.mjs';

const contentRoot = path.join(site, 'components/content');
const manifestPath = path.join(site, 'components/manifest.json');
const repositoryRoot = path.dirname(site);
const REPOSITORY = 'melodee-project/melodee';
// Current API and component versions are derived from the authoritative inputs,
// never hand-maintained here: the OpenAPI artifact owns the contract version and
// versions.lock.json owns the component source versions.
const contract = readJson(path.join(repositoryRoot, 'api/openapi/v1/openapi.json'));
const contractVersion = contract.info.version;
const apiMajor = String(contract['x-melodee-api-major'] ?? '1');
const lock = readJson(path.join(repositoryRoot, 'versions.lock.json'));
const componentVersion = (id) => lock.components[id].source_version;

const COMPONENTS = [
  {
    id: 'melodee-api',
    sourcePath: 'api',
    version: componentVersion('api'),
    license: 'MIT',
    status: `distribution ${componentVersion('api')} candidate; container image published to GHCR with a registry-confirmed pinned digest; not independently production-qualified or security-reviewed`,
    compatibility: `Native contract ${contractVersion} (URL major /api/v${apiMajor}). CLI and browser clients in this distribution vendor the same contract; cross-version compatibility is not qualified.`,
    docs: [
      ['docs/api-versioning.md', 'versioning', 'Versioning'],
      ['docs/contract-compatibility.md', 'contract-compatibility', 'Contract compatibility'],
      ['docs/browser-sessions.md', 'browser-sessions', 'Browser & native sessions'],
      ['docs/mql.md', 'mql', 'MQL'],
      ['docs/public-sharing.md', 'public-sharing', 'Public sharing'],
      ['docs/public-profiles.md', 'public-profiles', 'Public profiles'],
      ['docs/compatibility-opensubsonic.md', 'opensubsonic', 'OpenSubsonic adapter'],
      ['docs/compatibility-jellyfin.md', 'jellyfin', 'Jellyfin adapter'],
      ['docs/deployment.md', 'deployment', 'Deployment candidate'],
      ['docs/auth-refresh.md', 'session-refresh', 'Session refresh'],
      ['docs/notifications.md', 'notifications', 'Notifications'],
      ['docs/backup-restore.md', 'backup-restore', 'Backup & restore'],
    ],
  },
  {
    id: 'melodee-cli',
    sourcePath: 'cli',
    version: componentVersion('cli'),
    license: 'MIT',
    status: `source candidate ${componentVersion('cli')}; container image published to GHCR with a pinned digest; native release archives remain unpublished and unsigned; complete gate and disposable live suite are the qualification authority; not production-qualified`,
    compatibility: `Implements the native API ${contractVersion} client surface vendored from api/openapi/v1/openapi.json. Native release archives are not yet published as a stable package.`,
    docs: [
      ['README.md', 'overview', 'Overview'],
      ['docs/installation.md', 'installation', 'Installation'],
      ['docs/configuration.md', 'configuration', 'Configuration'],
      ['docs/commands.md', 'commands', 'Commands'],
      ['docs/administration.md', 'administration', 'Administration'],
      ['docs/migration.md', 'migration', 'Migration'],
    ],
  },
  {
    id: 'melodee-admin-ui',
    sourcePath: 'admin-ui',
    version: componentVersion('admin-ui'),
    license: 'MIT',
    status: `release candidate ${componentVersion('admin-ui')}; container image published to GHCR with a pinned digest; not independently production-qualified or security-reviewed`,
    compatibility: `Generated against native API ${contractVersion} from api/openapi/v1/openapi.json. Compatibility with earlier contracts is not qualified.`,
    docs: [
      ['README.md', 'overview', 'Overview'],
      ['docs/authentication.md', 'authentication', 'Authentication'],
      ['docs/administration.md', 'administration', 'Administration'],
      ['docs/deployment.md', 'deployment', 'Deployment'],
      ['docs/operations.md', 'operations', 'Operations'],
      ['docs/troubleshooting.md', 'troubleshooting', 'Troubleshooting'],
      ['docs/versioning.md', 'versioning', 'Versioning'],
    ],
  },
  {
    id: 'melodee-auth-ui',
    sourcePath: 'auth-ui',
    version: componentVersion('auth-ui'),
    license: 'MIT',
    status: 'A0–A10 implemented and verified on a disposable real API stack; container image published to GHCR with a pinned digest; not independently security-reviewed',
    compatibility: `Vendors native API ${contractVersion} and is verified against a disposable stack. Live Google, physical/synchronized authenticators and independent security approval remain external.`,
    docs: [
      ['README.md', 'overview', 'Overview'],
      ['docs/getting-started.md', 'getting-started', 'Getting started'],
      ['docs/account-security.md', 'account-security', 'Account security'],
      ['docs/passkeys.md', 'passkeys', 'Passkeys'],
      ['docs/recovery-and-bootstrap.md', 'recovery-and-bootstrap', 'Recovery & bootstrap'],
      ['docs/automation-credentials.md', 'automation-credentials', 'Automation credentials'],
      ['docs/operations.md', 'operations', 'Operations'],
      ['docs/release-and-upgrade.md', 'release-and-upgrade', 'Release & upgrade'],
      ['docs/troubleshooting.md', 'troubleshooting', 'Troubleshooting'],
    ],
  },
];

// Independent repositories. Their imported copies are preserved, not re-read.
const EXTERNAL_COMPONENTS = [
  {
    id: 'melodee-android-app',
    repository: 'melodee-project/melodee-android-app',
    sourceCommit: 'cb66e26b08441a8e80688f72b3720bb5e30ea6fc',
    version: '0.1.0-starter',
  },
  {
    id: 'meloamp',
    repository: 'melodee-project/meloamp',
    sourceCommit: '0c3aed5f39ba73b48b9bb9ff00e3ede02c6f56eb',
    version: '1.5.0',
  },
];

let component = null;

function fail(message) {
  console.error(`FAIL ${message}`);
  process.exit(1);
}

function sourceFile(relative) {
  const clean = path.posix.normalize(relative);
  if (clean.startsWith('..') || path.posix.isAbsolute(clean)) fail(`${component.id}: refused to read ${relative}`);
  const absolute = path.join(repositoryRoot, component.sourcePath, clean);
  if (!fs.statSync(absolute, {throwIfNoEntry: false})?.isFile()) fail(`${component.id}: missing source file ${component.sourcePath}/${clean}`);
  return fs.readFileSync(absolute);
}

function cleanMarkdownTitle(markdown) {
  const match = markdown.match(/^#\s+(.+?)\s*$/m);
  if (!match) return {title: null, body: markdown};
  const body = markdown.slice(0, match.index) + markdown.slice(match.index + match[0].length);
  return {title: match[1].trim(), body};
}

function escapeHtml(value) {
  return String(value).replace(/[&<>"']/g, character => ({'&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;'}[character]));
}

function resolveSourcePath(fromFile, target) {
  const clean = target.split('#')[0].split('?')[0];
  const resolved = path.posix.normalize(path.posix.join(path.posix.dirname(fromFile), clean));
  if (resolved.startsWith('..')) return null;
  return resolved;
}

function targetDocFor(componentId, sourcePath) {
  const found = COMPONENTS.find(item => item.id === componentId)?.docs.find(([source]) => source === sourcePath);
  return found ? `/components/${componentId}/${found[1]}/` : null;
}

function treeUrl() {
  return `https://github.com/${REPOSITORY}/tree/main/${component.sourcePath}`;
}

function blobUrl(resolved, suffix = '') {
  return `https://github.com/${REPOSITORY}/blob/main/${component.sourcePath}/${resolved}${suffix}`;
}

function rawUrl(resolved) {
  return `https://github.com/${REPOSITORY}/raw/main/${component.sourcePath}/${resolved}`;
}

function rewriteLinkTarget(target, fromFile) {
  if (!target || target.startsWith('#') || /^[a-z][a-z0-9+.-]*:/i.test(target) || target.startsWith('//') || target.startsWith('/') || target.startsWith('./assets/')) return target;
  if (target.startsWith('assets/')) return `./${target}`;
  const [clean, ...suffixParts] = target.split('#');
  const suffix = suffixParts.length ? `#${suffixParts.join('#')}` : '';
  const resolved = resolveSourcePath(fromFile, clean);
  if (!resolved) {
    // The target escapes the component's own directory (for example a link
    // to the repository-root design/ADR/ tree). Resolve it against the
    // repository root and publish it as a repository blob URL; when it still
    // escapes the repository, leave it untouched.
    const fromRoot = path.posix.normalize(
      path.posix.join(component.sourcePath, path.posix.dirname(fromFile), clean),
    );
    if (fromRoot.startsWith('..') || path.posix.isAbsolute(fromRoot)) return target;
    return `https://github.com/${REPOSITORY}/blob/main/${fromRoot}${suffix}`;
  }
  const doc = targetDocFor(component.id, resolved);
  if (doc) return `${doc}${suffix}`;
  if (/openapi\/v1\/openapi\.json$/.test(resolved)) return `/api-reference/${suffix}`;
  return blobUrl(resolved, suffix);
}

function rewriteLinks(markdown, fromFile) {
  return markdown.replace(/\]\(([^)\s]+)\)/g, (match, target) => `](${rewriteLinkTarget(target, fromFile)})`);
}

function rewriteHtmlLinks(html, fromFile) {
  return html.replace(/\b(href|src)\s*=\s*(["'])([^"']*)\2/gi, (match, attribute, quote, value) => {
    if (/^[a-z][a-z0-9+.-]*:/i.test(value) || value.startsWith('#') || value.startsWith('//') || value.startsWith('./assets/')) return match;
    const resolved = resolveSourcePath(fromFile, value);
    if (!resolved) return match;
    if (attribute.toLowerCase() === 'href') {
      const doc = targetDocFor(component.id, resolved);
      if (doc) return `${attribute}=${quote}${doc}${quote}`;
      return `${attribute}=${quote}${blobUrl(resolved)}${quote}`;
    }
    return `${attribute}=${quote}${rawUrl(resolved)}${quote}`;
  });
}

function copyImages(markdown, fromFile, assetDir) {
  const seen = new Map();
  const copy = sourcePath => {
    const resolved = resolveSourcePath(fromFile, sourcePath);
    if (!resolved) return null;
    const bytes = sourceFile(resolved);
    const digest = sha256(bytes).slice(0, 12);
    const name = `${digest}-${path.posix.basename(resolved).replace(/[^A-Za-z0-9._-]/g, '-')}`;
    const destination = path.join(assetDir, name);
    if (!seen.has(resolved)) {
      fs.mkdirSync(assetDir, {recursive: true});
      fs.writeFileSync(destination, bytes);
      seen.set(resolved, {source: resolved, target: `assets/${name}`, sha256: sha256(bytes)});
    }
    return `assets/${name}`;
  };
  markdown = markdown.replace(/!\[([^\]]*)\]\(([^)\s]+)(?:\s+"[^"]*")?\)/g, (match, alt, target) => {
    if (/^[a-z][a-z0-9+.-]*:/i.test(target) || target.startsWith('//')) return match;
    const copied = copy(target.split('#')[0].split('?')[0]);
    return copied ? `![${alt}](./${copied})` : match;
  });
  markdown = markdown.replace(/(<img\b[^>]*\bsrc\s*=\s*)(["'])([^"']*)\2/gi, (match, prefix, quote, target) => {
    if (/^[a-z][a-z0-9+.-]*:/i.test(target) || target.startsWith('//')) return match;
    const copied = copy(target);
    return copied ? `${prefix}${quote}./${copied}${quote}` : match;
  });
  return {markdown, assets: [...seen.values()]};
}

function frontMatter(title, sidebarLabel, slug) {
  return `---\ntitle: ${JSON.stringify(title)}\nsidebar_label: ${JSON.stringify(sidebarLabel)}\nslug: ${JSON.stringify(slug)}\ncustom_edit_url: null\n---\n\n`;
}

function provenanceBanner() {
  return `<div class="component-provenance" data-component="${escapeHtml(component.id)}" data-source-path="${escapeHtml(component.sourcePath)}">\n<strong>Imported component documentation.</strong> Source: <a href="${treeUrl()}">${REPOSITORY}</a> under <code>${component.sourcePath}/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>${component.version}</code>. License ${component.license}. Status: ${escapeHtml(component.status)}. This is the component's documentation, not proof of a distribution release or production qualification.\n</div>\n\n`;
}

function processComponent() {
  const componentDir = path.join(contentRoot, component.id);
  fs.rmSync(componentDir, {recursive: true, force: true});
  fs.mkdirSync(componentDir, {recursive: true});
  const docs = [];
  for (const [sourceName, slug, sidebarLabel] of component.docs) {
    const bytes = sourceFile(sourceName);
    const sourceDigest = sha256(bytes);
    let markdown = bytes.toString('utf8');
    const {title: extractedTitle, body} = cleanMarkdownTitle(markdown);
    const title = extractedTitle ?? `${component.id} — ${sidebarLabel}`;
    markdown = body;
    const assetDir = path.join(componentDir, 'assets');
    const copied = copyImages(markdown, sourceName, assetDir);
    markdown = copied.markdown;
    // Docusaurus processes Markdown images but not relative raw-HTML <img> paths.
    markdown = markdown.replace(/<img\b([^>]*)\bsrc=(["'])(\.?\/?assets\/[^"']+)\2([^>]*)>/gi, (match, before, quote, src, after) => {
      const alt = `${before} ${after}`.match(/\balt=(["'])([^"']*)\1/i)?.[2] ?? '';
      return `![${alt}](${src})`;
    });
    markdown = rewriteLinks(markdown, sourceName);
    markdown = rewriteHtmlLinks(markdown, sourceName);
    for (const repair of component.linkRepairs ?? []) markdown = markdown.replaceAll(`(${repair.target})`, `(${repair.replacement})`);
    const output = frontMatter(title, sidebarLabel, `/${component.id}/${slug}/`)
      + provenanceBanner()
      + markdown.trim()
      + '\n';
    const destination = path.join(componentDir, `${slug}.md`);
    fs.writeFileSync(destination, output);
    docs.push({
      source: sourceName,
      target: `components/content/${component.id}/${slug}.md`,
      slug,
      title,
      sidebarLabel,
      sourceSha256: sourceDigest,
      outputSha256: sha256(Buffer.from(output)),
      assets: copied.assets,
    });
  }
  const indexBody = provenanceBanner() + `<div class="component-summary">\n<dl>\n<dt>Source version</dt><dd><code>${component.version}</code></dd>\n<dt>Source path</dt><dd><code>${component.sourcePath}/</code> (not commit-pinned)</dd>\n<dt>License</dt><dd>${component.license}</dd>\n<dt>Status</dt><dd>${escapeHtml(component.status)}</dd>\n<dt>Compatibility</dt><dd>${escapeHtml(component.compatibility)}</dd>\n</dl>\n</div>\n\n## Upstream authority\n\n[${REPOSITORY}](${treeUrl()}) under \`${component.sourcePath}/\` is authoritative for this component's code, contract and implementation evidence. The guides below are deterministic imports of selected user-facing files from that directory. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Internal \`design/\` and evidence material is not published.\n\n## Imported guides\n\n${docs.map(doc => `- [${doc.title}](/components/${component.id}/${doc.slug}/) — from \`${doc.source}\``).join('\n')}\n\n## Availability boundary\n\nSource documentation, a version string, a tag or a successful synthetic test does not establish a supported installation. Check [releases](/releases/) and the distribution's qualification evidence before treating this component as available.\n`;
  const indexOutput = frontMatter(`${component.id} component documentation`, 'Overview', `/${component.id}/`) + indexBody;
  const indexPath = path.join(componentDir, 'index.md');
  fs.writeFileSync(indexPath, indexOutput);
  docs.unshift({
    source: null,
    target: `components/content/${component.id}/index.md`,
    slug: 'index',
    title: `${component.id} component documentation`,
    sidebarLabel: 'Overview',
    sourceSha256: null,
    outputSha256: sha256(Buffer.from(indexOutput)),
    assets: [],
  });
  return {
    id: component.id,
    repository: REPOSITORY,
    sourcePath: component.sourcePath,
    sourceCommit: null,
    version: component.version,
    license: component.license,
    status: component.status,
    compatibility: component.compatibility,
    linkRepairs: component.linkRepairs ?? [],
    docs,
  };
}

function preservedExternalComponents() {
  if (!fs.existsSync(manifestPath)) fail('components/manifest.json is required to preserve the out-of-scope external component imports');
  const previous = readJson(manifestPath);
  const byId = new Map((previous.components ?? []).map(entry => [entry.id, entry]));
  const preserved = [];
  for (const expected of EXTERNAL_COMPONENTS) {
    const entry = byId.get(expected.id);
    if (!entry) fail(`components/manifest.json has no preserved entry for ${expected.id}`);
    if (entry.repository !== expected.repository || entry.sourceCommit !== expected.sourceCommit || entry.version !== expected.version) fail(`${expected.id}: external component provenance changed; review it explicitly instead of reimporting`);
    for (const doc of entry.docs ?? []) {
      const file = path.join(site, doc.target);
      if (!fs.statSync(file, {throwIfNoEntry: false})?.isFile()) fail(`${expected.id}: preserved document is missing: ${doc.target}`);
      if (sha256(fs.readFileSync(file)) !== doc.outputSha256) fail(`${expected.id}: preserved document hash mismatch: ${doc.target}`);
      for (const asset of doc.assets ?? []) {
        const assetPath = path.join(site, 'components/content', expected.id, asset.target ?? '');
        if (!fs.statSync(assetPath, {throwIfNoEntry: false})?.isFile() || sha256(fs.readFileSync(assetPath)) !== asset.sha256) fail(`${expected.id}: preserved asset hash mismatch: ${asset.target}`);
      }
    }
    preserved.push(entry);
  }
  return preserved;
}

function main() {
  if (process.argv.length > 2) fail('import:components takes no arguments; bundled components are read from ../api, ../cli, ../admin-ui and ../auth-ui');
  const external = preservedExternalComponents();
  for (const item of COMPONENTS) fs.rmSync(path.join(contentRoot, item.id), {recursive: true, force: true});
  fs.mkdirSync(contentRoot, {recursive: true});
  const components = [];
  for (const item of COMPONENTS) {
    component = item;
    components.push(processComponent());
    console.log(`Imported ${component.id} from ${component.sourcePath}/: ${component.docs.length + 1} pages.`);
  }
  for (const entry of external) console.log(`Preserved ${entry.id} at ${entry.sourceCommit}: ${entry.docs.length} pages.`);
  const manifest = {
    schema: 1,
    generatedBy: 'website/scripts/import-components.mjs',
    policy: 'User-facing documentation only. design/, evidence/, fixtures, generated clients and internal review packages are not imported. Presentation copies are deterministic outputs; edit the authoritative component source, not components/content/.',
    components: [...components, ...external],
  };
  writeJson(manifestPath, manifest);
  console.log(`Wrote ${manifestPath} (${manifest.components.reduce((sum, item) => sum + item.docs.length, 0)} pages).`);
}

main();
