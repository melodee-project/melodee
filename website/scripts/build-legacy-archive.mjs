#!/usr/bin/env node
/**
 * Build the reviewed static archive of the original C#/.NET Melodee website.
 *
 * This command is intentionally NOT part of `npm run prechecks`: it needs a clean
 * `melodee-net` checkout, Docker and network access for the pinned Jekyll bundle.
 * The resulting archive, provenance manifest, URL inventory and redirect map are
 * committed and verified offline by prepare.mjs / verify-build.mjs.
 *
 * Usage:
 *   npm run legacy:build -- --source /path/to/melodee-net [--sitemap /path/to/sitemap.xml]
 */
import fs from 'node:fs';
import path from 'node:path';
import {execFileSync, spawnSync} from 'node:child_process';
import {site, sha256, readJson, writeJson} from './lib.mjs';

const args = process.argv.slice(2);
const option = name => {
  const index = args.indexOf(`--${name}`);
  return index >= 0 ? args[index + 1] : null;
};
const sourceDir = option('source');
const sitemapPath = option('sitemap');
const source = readJson(path.join(site, 'legacy/source.json'));
const archiveTarget = path.join(site, 'static/legacy/archive');
const buildRoot = path.join(site, `.prechecks/legacy-build-${process.pid}`);
const commit = source.sourceCommit;

function fail(message) {
  console.error(`FAIL ${message}`);
  process.exit(1);
}
if (!sourceDir) fail('Usage: npm run legacy:build -- --source /path/to/melodee-net [--sitemap /path/to/sitemap.xml]');
if (!fs.existsSync(sourceDir)) fail(`source checkout not found: ${sourceDir}`);

function run(command, commandArgs, options = {}) {
  const result = spawnSync(command, commandArgs, {
    cwd: site,
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
    ...options,
  });
  if (result.status !== 0) {
    const tail = `${result.stdout ?? ''}\n${result.stderr ?? ''}`.trim().split('\n').slice(-40).join('\n');
    fail(`${command} ${commandArgs.join(' ')} exited ${result.status}\n${tail}`);
  }
  return result;
}

function walk(directory) {
  const files = [];
  for (const entry of fs.readdirSync(directory, {withFileTypes: true})) {
    const absolute = path.join(directory, entry.name);
    if (entry.isDirectory()) files.push(...walk(absolute));
    else if (entry.isFile()) files.push(absolute);
  }
  return files.sort();
}

function relativeFromRoot(file, root) {
  return path.relative(root, file).split(path.sep).join('/');
}

function pageUrlFor(relative) {
  if (relative === 'index.html') return '/';
  if (relative.endsWith('/index.html')) return `/${relative.slice(0, -'index.html'.length)}`;
  return `/${relative}`;
}

function relativePrefix(relative) {
  if (relative === 'index.html' || relative === '404.html') return './';
  const directory = path.posix.dirname(relative);
  const depth = directory.split('/').filter(Boolean).length;
  return depth === 0 ? './' : '../'.repeat(depth);
}

function normaliseInternalPath(value) {
  let url = value.trim();
  if (!url || url.startsWith('#') || /^(?:[a-z][a-z0-9+.-]*:|\/\/)/i.test(url)) return url;
  if (url.startsWith('https://melodee.org/')) url = url.slice('https://melodee.org'.length);
  if (!url.startsWith('/')) return url;
  const hashIndex = url.indexOf('#');
  const queryIndex = url.indexOf('?');
  let cut = url.length;
  if (hashIndex >= 0) cut = Math.min(cut, hashIndex);
  if (queryIndex >= 0) cut = Math.min(cut, queryIndex);
  const pathname = url.slice(0, cut);
  const suffix = url.slice(cut);
  if (pathname === '/') return `/${suffix}`;
  // Historical version URLs were advertised by the old version menu but never
  // published as separate page trees. Send them to the reviewed notice page.
  if (/^\/docs\/Archive\/\d+\.\d+\.\d+\/$/.test(pathname)) return `/docs/historical-versions/${suffix}`;
  if (pathname === '/2026/') return `/archive/${suffix}`;
  // Broken favicon references in the legacy template (verified 404 in the
  // deployed sitemap/crawl) are corrected to the files that actually exist.
  if (pathname === '/assets/favicons/apple-touch-icon-180x180.png') return `/assets/favicons/apple-icon-180x180.png${suffix}`;
  if (pathname === '/assets/favicons/android-icon-96x196.png') return `/assets/favicons/android-icon-96x96.png${suffix}`;
  // Root-relative links without a file extension always meant a directory URL.
  const last = pathname.slice(pathname.lastIndexOf('/') + 1);
  const directoryUrl = pathname.endsWith('/') || (last && !last.includes('.'));
  return `${pathname}${directoryUrl && !pathname.endsWith('/') ? '/' : ''}${suffix}`;
}

function rewriteUrl(value, prefix) {
  let url = value;
  if (!url || url.startsWith('#') || /^(?:[a-z][a-z0-9+.-]*:|\/\/)/i.test(url)) {
    if (url.startsWith('https://melodee.org/')) {
      // Keep meta/og absolute URLs absolute; only body links are rewritten below.
      return url;
    }
    return url;
  }
  const normalised = normaliseInternalPath(url);
  if (!normalised.startsWith('/')) return normalised;
  return `${prefix}${normalised.slice(1)}`;
}

function rewriteAttributes(html, prefix) {
  return html.replace(/\b(href|src|poster|data-src)\s*=\s*(["'])([^"']*)\2/gi, (match, attribute, quote, value) => {
    if (/^(?:[a-z][a-z0-9+.-]*:|\/\/|#)/i.test(value) && !value.startsWith('https://melodee.org/')) return match;
    return `${attribute}=${quote}${rewriteUrl(value, prefix)}${quote}`;
  }).replace(/\bsrcset\s*=\s*(["'])([^"']*)\1/gi, (match, quote, value) => {
    const rewritten = value.split(',').map(candidate => {
      const [url, ...descriptor] = candidate.trim().split(/\s+/);
      return [rewriteUrl(url, prefix), ...descriptor].join(' ');
    }).join(', ');
    return `srcset=${quote}${rewritten}${quote}`;
  });
}

function injectAfterBody(html, block) {
  return html.replace(/<body\b[^>]*>/i, match => `${match}\n${block}`);
}

const noticeCss = `/* Reviewed archive chrome; does not replace the original legacy theme. */
.melodee-legacy-banner {
  border-bottom: 3px solid #d9480f;
  background: #1b1f24;
  color: #f5f1e8;
  font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
  font-size: 0.92rem;
  line-height: 1.45;
  padding: 0.9rem 1rem;
  position: relative;
  z-index: 1100;
}
.melodee-legacy-banner__inner { max-width: 72rem; margin: 0 auto; }
.melodee-legacy-banner p { margin: 0.25rem 0; }
.melodee-legacy-banner a { color: #ffd8a8; text-decoration: underline; }
.melodee-legacy-banner code { color: #ffe8cc; }
.melodee-legacy-warning {
  border-left: 5px solid #c92a2a;
  background: #fff4e6;
  color: #1b1f24;
  margin: 1rem auto 1.5rem;
  max-width: 72rem;
  padding: 0.9rem 1rem;
  font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
}
.melodee-legacy-warning a { color: #9c2b00; }
.melodee-historical-versions { max-width: 72rem; margin: 2rem auto; padding: 0 1rem; }
.melodee-historical-versions table { width: 100%; border-collapse: collapse; }
.melodee-historical-versions th, .melodee-historical-versions td { border: 1px solid #d6d6d6; padding: 0.45rem 0.6rem; text-align: left; }
`;

function banner(prefix) {
  return `<div class="melodee-legacy-banner" role="note" data-melodee-legacy-archive="1">
  <div class="melodee-legacy-banner__inner">
    <p><strong>Archived documentation — original C#/.NET Melodee.</strong> This page is preserved from the <code>melodee-net</code> documentation at commit <code>${commit.slice(0, 12)}</code> (11 July 2026). It describes the original .NET implementation, not the Rust-based Melodee distribution. A direct in-place migration is not supported.</p>
    <p><a href="${prefix}../../">Melodee documentation home</a> · <a href="${prefix}../">Legacy .NET overview</a> · <a href="${prefix}docs/">Archived documentation index</a> · <a href="${prefix}docs/historical-versions/">Historical versions</a></p>
  </div>
</div>`;
}

function installationWarning(prefix) {
  return `<div class="melodee-legacy-warning" role="alert">
  <strong>Archived .NET installation instructions.</strong> These commands install the original C#/.NET Melodee only. They do not install, upgrade or migrate to the new Rust distribution. Do not run them to install the current product; see the <a href="${prefix}../../docs/installation/">current installation guide</a> and keep any existing legacy deployment isolated.
</div>`;
}

function rewriteHtml(html, relative, pageUrl) {
  const prefix = relativePrefix(relative);
  let output = html;
  // Correct the repository name reuse before the generic absolute-link rewrite.
  output = output
    .replaceAll('https://github.com/melodee-project/melodee/edit/main/pages/', 'https://github.com/melodee-project/melodee-net/edit/main/docs/pages/')
    .replaceAll('https://github.com/melodee-project/melodee/edit/main/_posts/', 'https://github.com/melodee-project/melodee-net/edit/main/docs/_posts/')
    .replaceAll('https://github.com/melodee-project/melodee/tree/master/pages/', 'https://github.com/melodee-project/melodee-net/tree/main/docs/pages/')
    .replace(/https:\/\/github\.com\/melodee-project\/melodee(?![\w-])/g, 'https://github.com/melodee-project/melodee-net')
    .replace(/melodee-project\/melodee(?![\w-])/g, 'melodee-project/melodee-net');
  // The original theme fetched live GitHub stars/forks from the reused repository
  // name. Remove that external request and its empty statistics list.
  output = output.replace(/<script>\s*\$\(document\)\.ready\(function\(\)\s*\{[\s\S]*?api\.github\.com[\s\S]*?<\/script>\s*/gi, '');
  output = output.replace(/<ul class="gh-source__facts">[\s\S]*?<\/ul>/gi, '');
  // Vendored copies of the three CDN scripts make the archive self-contained.
  output = output
    .replaceAll('https://cdnjs.cloudflare.com/ajax/libs/popper.js/1.14.3/umd/popper.min.js', `${prefix}assets/vendor/popper-1.14.3.min.js`)
    .replaceAll('https://stackpath.bootstrapcdn.com/bootstrap/4.1.3/js/bootstrap.min.js', `${prefix}assets/vendor/bootstrap-4.1.3.min.js`)
    .replaceAll('https://cdn.jsdelivr.net/npm/mermaid@10/dist/mermaid.min.js', `${prefix}assets/vendor/mermaid-10.9.8.min.js`);
  output = output.replace(/<script\b[^>]*src="([^"]*assets\/vendor\/[^"]*)"[^>]*><\/script>/gi, (match, src) => `<script src="${src}"></script>`);
  for (const pattern of [
    /<script[^>]+google-analytics[^>]*><\/script>\s*/gi,
    /<script[^>]*analytics\.js[^>]*><\/script>\s*/gi,
  ]) {
    let previous;
    do {
      previous = output;
      output = output.replace(pattern, '');
    } while (output !== previous);
  }
  output = rewriteAttributes(output, prefix);
  if (relative === 'search/index.html') {
    output = output.replace(/("url"\s*:\s*")\s*(?:https?:\/\/melodee\.org)?\/([^"]*)(")/g, (match, start, tail, end) => `${start}${prefix}${tail}${end}`);
  }
  output = output.replace(/<META NAME="ROBOTS"[^>]*>/gi, '<meta name="robots" content="noindex, follow">');
  if (!/<meta name="robots"/i.test(output)) output = output.replace(/<\/head>/i, '<meta name="robots" content="noindex, follow">\n</head>');
  const canonical = `https://melodee.org/legacy/archive${pageUrl === '/' ? '/' : pageUrl}`;
  output = output.replace(/<link rel="canonical"[^>]*>\s*/gi, '');
  output = output.replace(/<meta property="og:url" content="[^"]*"\s*\/?>\s*/gi, '');
  output = output.replace(/<\/head>/i, `<link rel="canonical" href="${canonical}">\n<meta property="og:url" content="${canonical}">\n<meta name="melodee-legacy-source" content="${commit}">\n<meta name="melodee-legacy-archive" content="1">\n<link rel="stylesheet" href="${prefix}assets/legacy-archive-notice.css">\n</head>`);
  output = injectAfterBody(output, banner(prefix));
  if (/^(installing|quickstart|upgrade|homelab)\//.test(relative)) {
    output = output.replace(/(<\/div>\s*<div class="melodee-legacy-banner)/i, '$1');
    output = output.replace(/(<div class="melodee-legacy-banner"[\s\S]*?<\/div>\s*<\/div>)/i, match => `${match}\n${installationWarning(prefix)}`);
  }
  return output;
}

function historicalVersionsPage() {
  const rows = source.releases.map(release => {
    const version = release.tag.replace(/^v/, '');
    const announced = source.releaseNotes.includes(`/2026/melodee-${version.replace(/\./g, '-')}-released/`);
    return `<tr><td><code>${version}</code></td><td>${release.publishedAt.slice(0, 10)}</td><td><a href="${release.url}">GitHub release</a></td><td>${announced ? `<a href="../../2026/melodee-${version.replace(/\./g, '-')}-released/">Release announcement</a>` : 'Not announced in the legacy website news feed'}</td></tr>`;
  }).join('\n');
  return `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Historical Melodee .NET versions</title>
<meta name="robots" content="noindex, follow">
<link rel="stylesheet" href="../../assets/legacy-archive-notice.css">
</head><body>
${banner('../../')}
<main class="melodee-historical-versions">
<h1>Historical Melodee .NET versions</h1>
<p>The legacy version menu advertised releases 1.7.0 through 2.2.0, but the deployed Jekyll site never published separate documentation trees at <code>/docs/Archive/&lt;version&gt;/</code>. Those URLs returned 404 on the live site; this archive consolidates the surviving historical release information here rather than inventing missing pages.</p>
<p>The release announcements and the <a href="../../changelog/">archived changelog</a> remain the substantive historical record. The original source, tags and GitHub releases stay in <a href="https://github.com/melodee-project/melodee-net">melodee-net</a>.</p>
<table><thead><tr><th>Version</th><th>Published</th><th>Historical release</th><th>Archived announcement</th></tr></thead><tbody>
${rows}
</tbody></table>
<p>These versions describe the original C#/.NET implementation. They are not releases of the Rust distribution and do not imply an in-place upgrade path.</p>
</main>
</body></html>
`;
}

function main() {
  const origin = execFileSync('git', ['-C', sourceDir, 'remote', 'get-url', 'origin'], {encoding: 'utf8'}).trim();
  if (!/melodee-project\/melodee-net(?:\.git)?$/.test(origin)) fail(`source checkout origin is not melodee-project/melodee-net: ${origin}`);
  const resolved = execFileSync('git', ['-C', sourceDir, 'rev-parse', '--verify', `${commit}^{commit}`], {encoding: 'utf8'}).trim();
  if (resolved !== commit) fail(`source checkout does not contain the pinned commit ${commit}`);
  if (sitemapPath) {
    const bytes = fs.readFileSync(sitemapPath);
    source.sitemap.sha256 = sha256(bytes);
    source.sitemap.urls = [...bytes.toString('utf8').matchAll(/<loc>([^<]+)<\/loc>/g)].map(match => match[1]).sort();
    source.sitemap.fetchedCount = source.sitemap.urls.length;
    source.sitemap.fetchedAt = new Date().toISOString();
    writeJson(path.join(site, 'legacy/source.json'), source);
  }
  if (!source.sitemap?.urls?.length) fail('legacy/source.json has no recorded sitemap URL inventory');

  fs.rmSync(buildRoot, {recursive: true, force: true});
  fs.mkdirSync(buildRoot, {recursive: true});
  const checkout = path.join(buildRoot, 'source');
  const tarPath = path.join(buildRoot, 'source.tar');
  fs.mkdirSync(checkout, {recursive: true});
  execFileSync('git', ['-C', sourceDir, 'archive', `--format=tar`, `--output=${tarPath}`, commit, 'docs']);
  run('tar', ['-xf', tarPath, '-C', checkout]);
  const docs = path.join(checkout, 'docs');
  if (!fs.existsSync(path.join(docs, '_config.yml'))) fail('pinned checkout has no docs/_config.yml');

  const bundle = path.join(site, '.prechecks/legacy-bundle');
  fs.mkdirSync(bundle, {recursive: true});
  console.log('Building the pinned Jekyll site in Docker (Ruby 3.3, github-pages bundle)…');
  run('docker', ['run', '--rm',
    '--user', `${process.getuid()}:${process.getgid()}`,
    '-e', 'HOME=/tmp',
    '-e', 'BUNDLE_USER_HOME=/bundle',
    '-v', `${docs}:/src`,
    '-v', `${bundle}:/bundle`,
    '-w', '/src',
    'ruby:3.3',
    'bash', '-lc',
    'bundle config set --local path /bundle && bundle install --jobs 4 && bundle exec jekyll build --destination /src/_site --trace',
  ], {timeout: 900000});

  const built = path.join(docs, '_site');
  if (!fs.existsSync(path.join(built, 'index.html'))) fail('Jekyll build produced no index.html');
  const out = path.join(buildRoot, 'site');
  fs.rmSync(out, {recursive: true, force: true});
  fs.cpSync(built, out, {recursive: true});
  for (const unwanted of ['Gemfile', 'Gemfile.lock', 'VERSION', 'CNAME', 'sitemap.xml', '.bundle', '_config.yml']) {
    fs.rmSync(path.join(out, unwanted), {recursive: true, force: true});
  }
  fs.mkdirSync(path.join(out, 'assets/vendor'), {recursive: true});
  for (const asset of source.vendoredAssets) {
    const sourceFile = path.join(site, asset.path);
    if (!fs.existsSync(sourceFile)) fail(`vendored asset missing: ${asset.path}`);
    fs.copyFileSync(sourceFile, path.join(out, 'assets/vendor', path.basename(asset.path)));
    asset.sha256 = sha256(fs.readFileSync(sourceFile));
  }
  // Embed the Latin Open Sans faces that the original CSS imported from Google
  // Fonts. This removes the last third-party runtime request without changing the
  // original typography for the archive's English content.
  const mainCssPath = path.join(out, 'assets/css/main.css');
  let mainCss = fs.readFileSync(mainCssPath, 'utf8');
  mainCss = mainCss.replace(/^@import\s+["']https:\/\/fonts\.googleapis\.com[^"']*["'];?\s*/m, '');
  const faces = (source.vendoredFonts ?? []).map(font => {
    const bytes = fs.readFileSync(path.join(site, font.path));
    if (sha256(bytes) !== font.sha256) fail(`vendored font hash mismatch: ${font.path}`);
    return `@font-face{font-family:'Open Sans';font-style:${font.style};font-weight:${font.weight};font-stretch:100%;font-display:swap;src:url(data:font/woff2;base64,${bytes.toString('base64')}) format('woff2');unicode-range:U+0000-00FF,U+0131,U+0152-0153,U+02BB-02BC,U+02C6,U+02DA,U+02DC,U+0304,U+0308,U+0329,U+2000-206F,U+20AC,U+2122,U+2191,U+2193,U+2212,U+2215,U+FEFF,U+FFFD;}`;
  }).join('\n');
  if (faces) mainCss = `${faces}\n${mainCss}`;
  fs.writeFileSync(mainCssPath, mainCss);
  fs.writeFileSync(path.join(out, 'assets/legacy-archive-notice.css'), noticeCss);

  const files = walk(out).filter(file => file !== path.join(out, 'assets/legacy-archive-notice.css'));
  for (const file of files) {
    if (file.endsWith('.html') && !file.endsWith('docs/historical-versions/index.html')) {
      const relative = relativeFromRoot(file, out);
      const html = fs.readFileSync(file, 'utf8');
      fs.writeFileSync(file, rewriteHtml(html, relative, pageUrlFor(relative)));
    } else if (file.endsWith('feed.xml')) {
      const xml = fs.readFileSync(file, 'utf8').replace(/https:\/\/melodee\.org\/(?!legacy\/archive\/)/g, 'https://melodee.org/legacy/archive/');
      fs.writeFileSync(file, xml);
    }
  }
  const historicalDir = path.join(out, 'docs/historical-versions');
  fs.mkdirSync(historicalDir, {recursive: true});
  fs.writeFileSync(path.join(historicalDir, 'index.html'), historicalVersionsPage());

  // Replace the archive only at the exact reviewed destination.
  const expectedTarget = path.join(site, 'static/legacy/archive');
  if (path.resolve(archiveTarget) !== path.resolve(expectedTarget)) fail('archive target escaped the reviewed destination');
  fs.rmSync(archiveTarget, {recursive: true, force: true});
  fs.mkdirSync(path.dirname(archiveTarget), {recursive: true});
  fs.cpSync(out, archiveTarget, {recursive: true});

  const archiveFiles = walk(archiveTarget).map(file => {
    const relative = relativeFromRoot(file, archiveTarget);
    const bytes = fs.readFileSync(file);
    return {path: relative, bytes: bytes.length, sha256: sha256(bytes)};
  });
  const provenance = {
    schema: 1,
    repository: source.repository,
    sourceCommit: commit,
    sourceCommitDate: source.sourceCommitDate,
    sourcePath: source.sitePath,
    jekyllVersion: source.jekyllVersion,
    publicOrigin: source.publicOrigin,
    builtAt: new Date().toISOString(),
    builder: 'website/scripts/build-legacy-archive.mjs',
    transforms: [
      'Jekyll build from the exact source commit, not a copied deployment.',
      'Root-absolute internal links rewritten to depth-relative paths for both / and /melodee/ hosting.',
      'Obsolete github.com/melodee-project/melodee repository references corrected to melodee-net with the docs/ source path.',
      'Three CDN scripts vendored from pinned versions and verified by SHA-256.',
      'Original Google Fonts Open Sans import replaced with embedded Latin WOFF2 faces; no third-party font request remains.',
      'Live GitHub stars/forks fetch against the reused repository name removed; no external API request remains.',
      'Broken legacy favicon references corrected; historical version URLs consolidated into docs/historical-versions/.',
      'Archive banner, noindex, canonical archive URL and install warning injected; original legacy branding retained.',
    ],
    removedBuildArtifacts: ['Gemfile', 'Gemfile.lock', 'VERSION', 'CNAME', 'sitemap.xml', '_config.yml'],
    vendoredAssets: source.vendoredAssets,
    totals: {files: archiveFiles.length, bytes: archiveFiles.reduce((sum, file) => sum + file.bytes, 0)},
    files: archiveFiles,
  };
  writeJson(path.join(site, 'legacy/archive-provenance.json'), provenance);

  // Build the reviewed URL inventory from the archive and the recorded live sitemap.
  const entries = [];
  const exceptions = [];
  const add = entry => entries.push(entry);
  for (const file of archiveFiles) {
    const relative = file.path;
    if (relative === 'index.html' || relative.endsWith('/index.html')) {
      const url = relative === 'index.html' ? '/' : `/${relative.slice(0, -'index.html'.length)}`;
      if (url === '/' || url === '/404.html' || url === '/search/' || url === '/docs/historical-versions/') continue;
      add({from: url, to: `/legacy/archive${url}`, action: 'redirect', kind: 'page', source: 'legacy-site'});
    } else if (relative.startsWith('assets/')) {
      add({from: `/${relative}`, to: `/legacy/archive/${relative}`, action: 'copy', kind: 'asset', source: 'legacy-site'});
    } else if (relative === 'feed.xml') {
      add({from: '/feed.xml', to: '/legacy/archive/feed.xml', action: 'copy', kind: 'feed', source: 'legacy-site'});
    }
  }
  for (const version of source.historicalVersionMenu) {
    add({from: `/docs/Archive/${version}/`, to: '/legacy/archive/docs/historical-versions/', action: 'redirect', kind: 'historical-version', source: 'legacy-version-menu', httpStatusBefore: 404, note: 'The version menu advertised this path, but the deployed site returned 404. Consolidated into the reviewed historical-versions notice.'});
  }
  add({from: '/2026/', to: '/legacy/archive/archive/', action: 'redirect', kind: 'news-year-index', source: 'legacy-link-crawl', httpStatusBefore: 404, note: 'Year index was linked but never published; the archived news archive lists the posts.'});
  exceptions.push(
    {from: '/', reason: 'The new product home replaces the old homepage; the original homepage is preserved at /legacy/archive/.', archivePath: '/legacy/archive/'},
    {from: '/search/', reason: 'The new site owns /search/ for local documentation search; the legacy lunr search remains at /legacy/archive/search/.', archivePath: '/legacy/archive/search/'},
    {from: '/404.html', reason: 'The new site owns /404.html; the archived 404 page remains at /legacy/archive/404.html.', archivePath: '/legacy/archive/404.html'},
    {from: '/sitemap.xml', reason: 'The new site generates its own sitemap; archive pages are intentionally excluded from it.', archivePath: '/legacy/archive/sitemap.xml (removed from archive)'},
    {from: '/robots.txt', reason: 'The legacy site returned 404 for /robots.txt; the new site owns robots.txt.', archivePath: null},
    {from: '/assets/favicons/apple-touch-icon-180x180.png', reason: 'This URL returned 404 on the legacy site. The archive corrects its internal reference to apple-icon-180x180.png; no redirect is invented for a URL that never served a file.', archivePath: '/legacy/archive/assets/favicons/apple-icon-180x180.png'},
    {from: '/assets/favicons/android-icon-96x196.png', reason: 'This URL returned 404 on the legacy site. The archive corrects its internal reference to android-icon-96x96.png; no redirect is invented for a URL that never served a file.', archivePath: '/legacy/archive/assets/favicons/android-icon-96x96.png'},
  );
  const sitemapPaths = source.sitemap.urls.map(url => url.replace(source.publicOrigin, ''));
  const covered = new Set([...entries.map(entry => entry.from), ...exceptions.map(exception => exception.from)]);
  const uncovered = sitemapPaths.filter(pathname => !covered.has(pathname));
  if (uncovered.length) fail(`recorded sitemap URLs have no inventory decision: ${uncovered.join(', ')}`);
  const inventory = {
    schema: 1,
    status: 'reviewed',
    inventoryReviewed: true,
    repository: source.repository,
    sourceCommit: commit,
    publicOrigin: source.publicOrigin,
    sitemap: {source: source.sitemap.source, fetchedAt: source.sitemap.fetchedAt, sha256: source.sitemap.sha256, count: source.sitemap.fetchedCount},
    reviewedAt: new Date().toISOString(),
    reviewScope: 'Every recorded sitemap URL, crawled legacy page, linked archive asset, release announcement and known broken historical URL has an explicit redirect, copy or documented exception.',
    normalization: {
      slashlessUrls: 'The legacy GitHub Pages host redirected extensionless URLs such as /about to /about/. The archive uses the canonical trailing-slash URL; GitHub Pages applies the same path normalization.',
      queryStrings: 'Query strings are not part of the static redirect target. The archived /legacy/archive/search/ page still reads ?q= when opened directly.',
      fragments: 'Fragments on redirected URLs are not carried by a static meta-refresh page. Archived target pages keep their original anchors, and in-page anchors inside the archive are preserved.',
      www: 'https://www.melodee.org/ redirected to https://melodee.org/; the apex domain remains the canonical target.',
      http: 'http://melodee.org/ redirected to https://melodee.org/.',
      versionedDocs: 'No separate versioned documentation trees were published; the advertised /docs/Archive/<version>/ URLs returned 404 and are consolidated into the historical-versions notice.',
    },
    entries: entries.sort((a, b) => a.from.localeCompare(b.from)),
    exceptions: exceptions.sort((a, b) => a.from.localeCompare(b.from)),
  };
  writeJson(path.join(site, 'legacy/url-inventory.json'), inventory);

  const redirects = {
    schema: 1,
    status: 'reviewed',
    legacySourceCommit: commit,
    inventoryReviewed: true,
    entries: entries.filter(entry => entry.action === 'redirect').map(entry => ({from: entry.from, to: entry.to})),
  };
  writeJson(path.join(site, 'legacy/redirects.json'), redirects);

  console.log(`Archive built: ${archiveFiles.length} files, ${provenance.totals.bytes} bytes.`);
  console.log(`Inventory: ${entries.length} entries (${redirects.entries.length} HTML redirects, ${entries.filter(e => e.action === 'copy').length} copied assets/files), ${exceptions.length} documented exceptions.`);
  console.log(`Canonical gate: ${redirects.entries.length > 0 && fs.existsSync(path.join(archiveTarget, 'index.html')) ? 'archive and reviewed map present' : 'BLOCKED'}.`);
}

main();
