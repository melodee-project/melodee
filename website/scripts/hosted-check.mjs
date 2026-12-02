#!/usr/bin/env node
// Verify an already-hosted Melodee website (GitHub Pages preview or the canonical
// custom domain). Unlike `browser-check.mjs` this never serves local files: it
// checks the real deployment over the network, so it proves what visitors see.
//
// Usage:
//   node scripts/hosted-check.mjs --mode preview
//   node scripts/hosted-check.mjs --mode canonical --url https://melodee.org
//   node scripts/hosted-check.mjs --mode canonical --skip-inventory --json out.json
//
// The script is fail-closed: any missing route, wrong redirect, leaked preview
// base path, unexpected `noindex`, console error or same-origin 4xx/5xx makes it
// exit non-zero. It performs read-only requests only.
import fs from 'node:fs';
import path from 'node:path';
import {createRequire} from 'node:module';
import {fileURLToPath} from 'node:url';
import {chromium} from 'playwright';

const require = createRequire(import.meta.url);
const {siteSettings} = require('../site-settings.cjs');
const site = path.dirname(path.dirname(fileURLToPath(import.meta.url)));

function parseArgs(argv) {
  const options = {mode: process.env.MELODEE_WEBSITE_MODE || 'preview', url: null, json: null, skipInventory: false,
    skipBrowser: false, timeout: 30000};
  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index];
    if (arg === '--mode') options.mode = argv[++index];
    else if (arg === '--url') options.url = argv[++index];
    else if (arg === '--json') options.json = argv[++index];
    else if (arg === '--skip-inventory') options.skipInventory = true;
    else if (arg === '--skip-browser') options.skipBrowser = true;
    else if (arg === '--timeout') options.timeout = Number(argv[++index]);
    else if (arg === '--help' || arg === '-h') {
      process.stdout.write('usage: hosted-check.mjs [--mode preview|canonical] [--url ORIGIN] [--json FILE] [--skip-inventory] [--skip-browser] [--timeout MS]\n');
      process.exit(0);
    } else throw new Error(`Unknown argument: ${arg}`);
  }
  if (!['preview', 'canonical'].includes(options.mode)) throw new Error(`Invalid mode: ${options.mode}`);
  return options;
}

const options = parseArgs(process.argv.slice(2));
const settings = siteSettings(options.mode);
const origin = (options.url || settings.url).replace(/\/$/, '');
const baseUrl = settings.baseUrl;
const canonical = options.mode === 'canonical';
const results = [];
const failures = [];
const notes = [];

function record(name, ok, detail) {
  results.push({name, ok, detail});
  if (!ok) failures.push(`${name}: ${detail}`);
}

function url(relative) {
  const clean = String(relative ?? '').replace(/^\//, '');
  return `${origin}${baseUrl}${clean}`;
}

function normalizePath(value) {
  try {
    const parsed = new URL(value, `${origin}${baseUrl}`);
    return parsed.pathname.replace(/\/+$/, '') || '/';
  } catch {
    return null;
  }
}

async function fetchWithTimeout(target, init = {}) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), options.timeout);
  try {
    return await fetch(target, {...init, signal: controller.signal, redirect: init.redirect ?? 'follow'});
  } finally {
    clearTimeout(timer);
  }
}

async function text(target) {
  const response = await fetchWithTimeout(target);
  const body = await response.text();
  return {response, body};
}

// ---------------------------------------------------------------------------
// HTTP-level checks
// ---------------------------------------------------------------------------
async function httpChecks() {
  const home = await text(url('/'));
  record('homepage status', home.response.status === 200, `HTTP ${home.response.status} for ${url('/')}`);
  const robotsMeta = (home.body.match(/<meta[^>]+name="robots"[^>]*>/i) ?? [''])[0];
  if (canonical) {
    record('canonical homepage is indexable', !/noindex/i.test(robotsMeta),
      robotsMeta ? `found ${robotsMeta}` : 'no robots meta');
  } else {
    record('preview homepage is noindex', /noindex/i.test(robotsMeta),
      robotsMeta ? `found ${robotsMeta}` : 'no robots meta');
  }
  const ogImage = (home.body.match(/<meta[^>]+property="og:image"[^>]*content="([^"]+)"/i) ?? [])[1] ?? '';
  const expectedOg = canonical ? 'https://melodee.org/img/social-preview.png' : `${origin}${baseUrl}img/social-preview.png`;
  record('social preview image', ogImage === expectedOg, `og:image is ${ogImage || 'missing'}, expected ${expectedOg}`);
  const iconHref = (home.body.match(/<link[^>]+rel="icon"[^>]+sizes="32x32"[^>]+href="([^"]+)"/i) ?? [])[1] ?? '';
  record('favicon declared', iconHref.startsWith(baseUrl), `icon href ${iconHref || 'missing'}`);
  if (canonical) {
    const canonicalLink = (home.body.match(/<link[^>]+rel="canonical"[^>]+href="([^"]+)"/i) ?? [])[1] ?? '';
    record('canonical link tag', canonicalLink.startsWith('https://melodee.org/'), `rel=canonical is ${canonicalLink || 'missing'}`);
    const leaked = [...home.body.matchAll(/(?:href|src)="(\/melodee\/[^"]*)"/g)].map(match => match[1]);
    record('no preview base path in canonical HTML', leaked.length === 0,
      leaked.length ? `found ${leaked.slice(0, 5).join(', ')}` : 'no /melodee/ links');
  }

  const robots = await text(url('/robots.txt'));
  record('robots.txt status', robots.response.status === 200, `HTTP ${robots.response.status}`);
  if (canonical) {
    // The canonical site publishes the sitemap and points robots.txt at it. The
    // preview intentionally has neither an indexable sitemap nor an allow rule.
    const sitemap = await text(url('/sitemap.xml'));
    record('sitemap status', sitemap.response.status === 200, `HTTP ${sitemap.response.status}`);
    const sitemapOrigin = 'https://melodee.org/';
    const sitemapEntries = [...sitemap.body.matchAll(/<loc>([^<]+)<\/loc>/g)].map(match => match[1]);
    record('sitemap uses the canonical origin', sitemapEntries.length > 0 && sitemapEntries.every(entry => entry.startsWith(sitemapOrigin)),
      `${sitemapEntries.length} URLs, first ${sitemapEntries[0] ?? 'none'}`);
    record('sitemap excludes the legacy archive', sitemapEntries.every(entry => !entry.includes('/legacy/archive/')),
      sitemapEntries.filter(entry => entry.includes('/legacy/archive/')).length + ' archive URLs');
    record('robots.txt references the sitemap', /sitemap:\s*https?:\/\/\S+/i.test(robots.body), robots.body.split('\n')[0] ?? '');
    record('robots.txt disallows the legacy archive', /disallow:\s*\/legacy\/archive\//i.test(robots.body),
      robots.body.includes('Disallow: /legacy/archive/') ? 'present' : 'missing');
  } else {
    record('preview robots.txt blocks indexing', /disallow:\s*\/\s*$/im.test(robots.body),
      robots.body.replace(/\s+/g, ' ').trim().slice(0, 80));
  }

  if (canonical) {
    const www = await fetchWithTimeout(`${origin.replace('://', '://www.')}/`, {redirect: 'manual'});
    const location = www.headers.get('location') ?? '';
    record('www redirects to apex over HTTPS', [301, 308].includes(www.status) && location.startsWith('https://melodee.org/'),
      `HTTP ${www.status} Location ${location || '(none)'}`);
    const insecure = await fetchWithTimeout(`http://${new URL(origin).host}/`, {redirect: 'manual'});
    const insecureLocation = insecure.headers.get('location') ?? '';
    record('HTTP redirects to HTTPS', [301, 308].includes(insecure.status) && insecureLocation.startsWith('https://'),
      `HTTP ${insecure.status} Location ${insecureLocation || '(none)'}`);
  }

  for (const route of ['/docs/site/intro/', '/docs/installation/', '/docs/site/components/', '/api-reference/',
    '/legacy/', '/legacy/archive/', '/legacy/archive/installing/', '/releases/']) {
    const response = await fetchWithTimeout(url(route));
    record(`route ${route}`, response.status === 200, `HTTP ${response.status}`);
  }

  const archiveHome = await text(url('/legacy/archive/'));
  record('archive identifies the original .NET implementation',
    /original C#\/\.NET Melodee/.test(archiveHome.body) || /Archived documentation/.test(archiveHome.body),
    'archive banner text');
  const installPage = await text(url('/legacy/archive/installing/'));
  record('archived installation warning', /Archived \.NET installation instructions/.test(installPage.body),
    'legacy-only install warning');

  const oldAsset = await fetchWithTimeout(url('/assets/css/main.css'));
  record('historical asset preserved at its old path', oldAsset.status === 200 &&
    (oldAsset.headers.get('content-type') ?? '').includes('text/css'), `HTTP ${oldAsset.status}`);

  const about = await text(url('/about/'));
  const refresh = (about.body.match(/http-equiv="refresh"[^>]*content="[^"]*url=([^"]+)"/i) ??
    about.body.match(/content="[^"]*url=([^"]+)"/i) ?? [])[1] ?? '';
  record('historical /about/ redirects into the archive', /\/legacy\/archive\/about\/?$/.test(normalizePath(refresh) ?? ''),
    `redirect target ${refresh || 'missing'}`);
}

async function inventoryChecks() {
  const inventoryPath = path.join(site, 'legacy/url-inventory.json');
  const inventory = JSON.parse(fs.readFileSync(inventoryPath, 'utf8'));
  if (inventory.status !== 'reviewed' || inventory.inventoryReviewed !== true) {
    throw new Error('legacy URL inventory is not reviewed; refusing to verify');
  }
  const entries = inventory.entries;
  const mismatches = [];
  let redirects = 0;
  let copies = 0;
  const limit = 8;
  let cursor = 0;

  async function worker() {
    while (cursor < entries.length) {
      const entry = entries[cursor++];
      const target = url(entry.from);
      try {
        const response = await fetchWithTimeout(target);
        if (response.status !== 200) {
          mismatches.push(`${entry.from} -> HTTP ${response.status}`);
          continue;
        }
        if (entry.action === 'redirect') {
          redirects += 1;
          const body = await response.text();
          const match = body.match(/http-equiv="refresh"[^>]*url=([^"]+)"/i) ?? body.match(/url=([^"]+)"/i);
          const expected = normalizePath(`${baseUrl}${String(entry.to).replace(/^\//, '')}`);
          const actual = match ? normalizePath(match[1]) : null;
          if (!match || actual !== expected) mismatches.push(`${entry.from} redirects to ${match?.[1] ?? 'nothing'}, expected ${entry.to}`);
        } else {
          copies += 1;
          const type = response.headers.get('content-type') ?? '';
          if (type.includes('text/html')) mismatches.push(`${entry.from} is HTML; expected a copied ${entry.kind} file`);
        }
      } catch (error) {
        mismatches.push(`${entry.from} -> ${error.message}`);
      }
    }
  }
  await Promise.all(Array.from({length: limit}, () => worker()));
  record('historical inventory preserved', mismatches.length === 0,
    `${entries.length} entries (${redirects} redirects, ${copies} copies); ${mismatches.length} mismatches${mismatches.length ? `: ${mismatches.slice(0, 8).join('; ')}` : ''}`);

  const exceptions = inventory.exceptions.map(entry => entry.from);
  for (const exception of exceptions.filter(item => item === '/404.html')) {
    const response = await fetchWithTimeout(url(exception));
    record(`exception ${exception} still served`, response.status === 200, `HTTP ${response.status}`);
  }
  notes.push(`documented exceptions are not redirect targets: ${exceptions.join(', ')}`);
}

// ---------------------------------------------------------------------------
// Browser checks
// ---------------------------------------------------------------------------
async function browserChecks() {
  const browser = await chromium.launch({headless: true, ...(process.env.PLAYWRIGHT_CHANNEL ? {channel: process.env.PLAYWRIGHT_CHANNEL} : {})});
  const context = await browser.newContext({viewport: {width: 1280, height: 900}, colorScheme: 'dark'});
  const page = await context.newPage();
  const consoleErrors = [];
  const badResponses = [];
  page.on('console', message => { if (message.type() === 'error') consoleErrors.push(`${page.url()}: ${message.text()}`); });
  page.on('pageerror', error => consoleErrors.push(`${page.url()}: ${error.message}`));
  page.on('response', response => {
    const target = new URL(response.url());
    if (response.status() >= 400 && target.origin === new URL(origin).origin) badResponses.push(`${response.status()} ${response.url()}`);
  });
  const waitForHydration = async () => page.waitForFunction(() => document.documentElement.dataset.hasHydrated === 'true', null, {timeout: 45000});

  try {
    const homeResponse = await page.goto(url('/'), {waitUntil: 'load'});
    await waitForHydration();
    record('browser homepage', homeResponse?.status() === 200, `HTTP ${homeResponse?.status()}`);
    const home = await page.evaluate(() => {
      const logo = document.querySelector('img.melodee-mark');
      return {h1: document.querySelector('h1')?.innerText ?? '', title: document.title,
        theme: document.documentElement.dataset.theme ?? null,
        logoLoaded: Boolean(logo && logo.complete && logo.naturalWidth > 0), logoAlt: logo?.alt ?? '',
        overflow: document.documentElement.scrollWidth - window.innerWidth};
    });
    record('homepage heading and title', Boolean(home.h1) && Boolean(home.title), `${home.title} / ${home.h1}`);
    record('official logo renders', home.logoLoaded, `alt="${home.logoAlt}"`);
    record('dark theme is the default', home.theme === 'dark', `theme=${home.theme}`);

    const toggle = page.locator('button[class*="toggleButton"]').first();
    await toggle.waitFor({state: 'visible'});
    await page.waitForFunction(() => document.querySelector('button[class*="toggleButton"]')?.disabled === false, null, {timeout: 10000});
    await toggle.click();
    await page.waitForFunction(() => document.documentElement.dataset.theme === 'light', null, {timeout: 10000});
    record('light/dark toggle works', (await page.evaluate(() => document.documentElement.dataset.theme)) === 'light', 'switched to light');

    await page.setViewportSize({width: 390, height: 844});
    await page.goto(url('/'), {waitUntil: 'load'});
    await waitForHydration();
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
    record('mobile layout has no horizontal overflow', overflow <= 1, `overflow ${overflow}px at 390x844`);
    await page.setViewportSize({width: 1280, height: 900});

    for (const route of ['/docs/site/intro/', '/docs/site/components/', '/components/melodee-api/', '/releases/', '/legacy/']) {
      const response = await page.goto(url(route), {waitUntil: 'load'});
      await waitForHydration();
      const hasH1 = await page.locator('h1').first().isVisible().catch(() => false);
      record(`browser route ${route}`, response?.status() === 200 && hasH1, `HTTP ${response?.status()} h1=${hasH1}`);
    }

    await page.goto(url('/api-reference/'), {waitUntil: 'load'});
    await waitForHydration();
    const operations = await page.locator('[data-openapi-operation]').count();
    record('API reference operations render', operations >= 100, `${operations} operations`);

    await page.goto(url('/legacy/archive/'), {waitUntil: 'load'});
    const archive = await page.evaluate(() => ({
      banner: document.querySelector('[data-melodee-legacy-archive="1"]')?.textContent ?? '',
      h1: document.querySelector('h1')?.innerText ?? ''}));
    record('legacy archive banner in browser', /Archived documentation/.test(archive.banner) && Boolean(archive.h1),
      archive.banner.replace(/\s+/g, ' ').trim().slice(0, 120));

    await page.goto(url('/docs/site/architecture/'), {waitUntil: 'load'});
    await waitForHydration();
    let mermaid = false;
    try {
      await page.waitForSelector('.docusaurus-mermaid-container svg', {timeout: 20000});
      mermaid = true;
    } catch {}
    record('Mermaid renders as SVG', mermaid, mermaid ? 'diagram found' : 'no mermaid svg');

    await page.goto(url('/search/?q=installation'), {waitUntil: 'load'});
    await waitForHydration();
    await page.waitForSelector('article', {timeout: 20000}).catch(() => {});
    const searchResults = await page.locator('article').count();
    record('local search returns results', searchResults > 0, `${searchResults} results for "installation"`);

    await page.goto(url('/about/'), {waitUntil: 'load'});
    await page.waitForURL(/legacy\/archive\/about\/?$/, {timeout: 20000}).catch(() => {});
    record('historical /about/ reaches the archive in the browser', /\/legacy\/archive\/about\/?$/.test(new URL(page.url()).pathname),
      page.url());
  } finally {
    record('no browser console errors', consoleErrors.length === 0, `${consoleErrors.length}${consoleErrors.length ? `: ${consoleErrors.slice(0, 5).join(' | ')}` : ''}`);
    record('no same-origin 4xx/5xx responses', badResponses.length === 0, `${badResponses.length}${badResponses.length ? `: ${badResponses.slice(0, 5).join(' | ')}` : ''}`);
    await browser.close();
  }
}

// ---------------------------------------------------------------------------
async function main() {
  const started = Date.now();
  process.stdout.write(`Hosted check: mode=${options.mode} origin=${origin} baseUrl=${baseUrl}\n`);
  try { await httpChecks(); } catch (error) { record('HTTP checks completed', false, error.message); }
  if (!options.skipInventory) {
    try { await inventoryChecks(); } catch (error) { record('historical inventory checks completed', false, error.message); }
  }
  if (!options.skipBrowser) {
    try { await browserChecks(); } catch (error) { record('browser checks completed', false, error.message); }
  }
  const durationMs = Date.now() - started;
  for (const result of results) process.stdout.write(`${result.ok ? 'PASS' : 'FAIL'} ${result.name} — ${result.detail}\n`);
  for (const note of notes) process.stdout.write(`NOTE ${note}\n`);
  const summary = {mode: options.mode, origin, baseUrl, checkedAt: new Date().toISOString(), durationMs,
    passed: results.filter(result => result.ok).length, failed: failures.length, results, notes};
  if (options.json) {
    fs.mkdirSync(path.dirname(path.resolve(options.json)), {recursive: true});
    fs.writeFileSync(options.json, `${JSON.stringify(summary, null, 2)}\n`);
    process.stdout.write(`Wrote ${options.json}\n`);
  }
  if (failures.length) {
    process.stdout.write(`\nFAILED: ${failures.length} hosted check(s)\n`);
    process.exit(1);
  }
  process.stdout.write(`\nPASS: ${summary.passed} hosted checks in ${(durationMs / 1000).toFixed(1)}s\n`);
}

await main();
