#!/usr/bin/env node
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import {createRequire} from 'node:module';
import {chromium} from 'playwright';
import {site, readJson} from './lib.mjs';

const require = createRequire(import.meta.url);
const {siteSettings} = require('../site-settings.cjs');
const MIME = {'.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8', '.json': 'application/json; charset=utf-8', '.svg': 'image/svg+xml', '.webp': 'image/webp',
  '.png': 'image/png', '.ico': 'image/x-icon', '.woff2': 'font/woff2', '.txt': 'text/plain; charset=utf-8'};

function startServer(root, baseUrl) {
  const server = http.createServer((request, response) => {
    try {
      const url = new URL(request.url, 'http://127.0.0.1');
      const pathname = decodeURIComponent(url.pathname);
      if (!pathname.startsWith(baseUrl)) {
        response.writeHead(404, {'content-type': 'text/plain'});
        response.end('not found');
        return;
      }
      let relative = pathname.slice(baseUrl.length);
      if (!relative || relative.endsWith('/')) relative += 'index.html';
      else if (!path.posix.extname(relative)) relative += '/index.html';
      const file = path.join(root, relative);
      if (!file.startsWith(root) || !fs.existsSync(file) || !fs.statSync(file).isFile()) {
        response.writeHead(404, {'content-type': 'text/plain'});
        response.end('not found');
        return;
      }
      response.writeHead(200, {'content-type': MIME[path.extname(file)] ?? 'application/octet-stream'});
      fs.createReadStream(file).pipe(response);
    } catch {
      response.writeHead(500, {'content-type': 'text/plain'});
      response.end('server error');
    }
  });
  return new Promise(resolve => server.listen(0, '127.0.0.1', () => resolve({server, port: server.address().port})));
}

function normalizeText(value) {
  return String(value ?? '').replace(/\s+/g, ' ').trim();
}

async function waitForHydration(page) {
  await page.waitForFunction(() => document.documentElement.dataset.hasHydrated === 'true', null, {timeout: 20000});
}

async function homeMeasurements(page) {
  return page.evaluate(() => {
    const grid = document.querySelector('.melodee-grid');
    const logo = document.querySelector('img.melodee-mark');
    return {
      h1: document.querySelector('h1')?.innerText ?? '',
      theme: document.documentElement.dataset.theme ?? null,
      htmlBackground: getComputedStyle(document.documentElement).backgroundColor,
      bodyBackground: getComputedStyle(document.body).backgroundColor,
      gridColumns: grid ? getComputedStyle(grid).gridTemplateColumns.split(/\s+/).filter(Boolean).length : 0,
      logoAlt: logo?.alt ?? '',
      logoSrc: logo?.getAttribute('src') ?? '',
      logoLoaded: Boolean(logo && logo.complete && logo.naturalWidth > 0),
      overflow: document.documentElement.scrollWidth - window.innerWidth,
      title: document.title,
      ogImage: document.querySelector('meta[property="og:image"]')?.getAttribute('content') ?? '',
      robots: document.querySelector('meta[name="robots"]')?.getAttribute('content') ?? '',
      icon32: document.querySelector('link[rel="icon"][sizes="32x32"]')?.getAttribute('href') ?? '',
      appleTouch: document.querySelector('link[rel="apple-touch-icon"]')?.getAttribute('href') ?? '',
    };
  });
}

export async function runBrowserCheck({mode = 'local', buildDir = path.join(site, 'build'), screenshotsDir = null, updateBaseline = false, baselinePath = path.join(site, 'scripts/visual-baseline.json')} = {}) {
  const {baseUrl} = siteSettings(mode);
  const {server, port} = await startServer(buildDir, baseUrl);
  const origin = `http://127.0.0.1:${port}`;
  const url = relative => `${origin}${baseUrl}${String(relative).replace(/^\//, '')}`;
  const channel = process.env.PLAYWRIGHT_CHANNEL || undefined;
  const browser = await chromium.launch({headless: true, ...(channel ? {channel} : {})});
  const failures = [];
  const consoleErrors = [];
  const badResponses = [];
  const context = await browser.newContext({viewport: {width: 1280, height: 900}, colorScheme: 'dark'});
  const page = await context.newPage();
  page.on('console', message => { if (message.type() === 'error') consoleErrors.push(`${page.url()}: ${message.text()}`); });
  page.on('pageerror', error => consoleErrors.push(`${page.url()}: ${error.message}`));
  page.on('response', response => { if (response.status() >= 400 && response.url().startsWith(origin)) badResponses.push(`${response.status()} ${response.url()}`); });
  try {
    await page.goto(url('/'), {waitUntil: 'load'});
    await waitForHydration(page);
    const dark = await homeMeasurements(page);
    if (!dark.logoLoaded) failures.push('homepage logo did not load');
    if (!dark.h1) failures.push('homepage h1 is missing');
    if (dark.theme !== 'dark') failures.push(`expected initial dark theme, got ${dark.theme}`);
    if (dark.overflow > 1) failures.push(`desktop home overflows horizontally by ${dark.overflow}px`);
    if (mode === 'preview' && !dark.logoSrc.startsWith(baseUrl)) failures.push(`preview logo path does not use baseUrl ${baseUrl}: ${dark.logoSrc}`);
    const keyboard = [];
    for (let index = 0; index < 8; index += 1) {
      await page.keyboard.press('Tab');
      keyboard.push(await page.evaluate(() => {
        const element = document.activeElement;
        const style = getComputedStyle(element);
        return {tag: element?.tagName ?? '', label: (element?.innerText || element?.getAttribute('aria-label') || '').trim().slice(0, 80),
          outlineStyle: style.outlineStyle, outlineWidth: style.outlineWidth};
      }));
    }
    if (!keyboard.some(item => ['A', 'BUTTON', 'INPUT'].includes(item.tag))) failures.push('keyboard Tab did not reach an interactive element');
    if (!keyboard.some(item => item.outlineStyle !== 'none' && item.outlineWidth !== '0px')) failures.push('keyboard focus has no visible outline');
    if (screenshotsDir) {
      fs.mkdirSync(screenshotsDir, {recursive: true});
      await page.screenshot({path: path.join(screenshotsDir, `${mode}-home-dark.png`)});
    }
    const toggle = page.locator('button[class*="toggleButton"]').first();
    await toggle.waitFor({state: 'visible'});
    await page.waitForFunction(() => document.querySelector('button[class*="toggleButton"]')?.disabled === false, null, {timeout: 10000});
    await toggle.click();
    await page.waitForFunction(() => document.documentElement.dataset.theme === 'light', null, {timeout: 10000});
    // Let color transitions settle before measuring or capturing evidence.
    await page.waitForTimeout(400);
    const light = await homeMeasurements(page);
    if (light.theme !== 'light') failures.push('theme toggle did not switch to light mode');
    if (light.htmlBackground === dark.htmlBackground) failures.push('light and dark page backgrounds are identical');
    if (screenshotsDir) await page.screenshot({path: path.join(screenshotsDir, `${mode}-home-light.png`)});
    await page.setViewportSize({width: 390, height: 844});
    await page.goto(url('/'), {waitUntil: 'load'});
    await waitForHydration(page);
    const mobile = await homeMeasurements(page);
    if (mobile.overflow > 1) failures.push(`mobile home overflows horizontally by ${mobile.overflow}px`);
    if (screenshotsDir) await page.screenshot({path: path.join(screenshotsDir, `${mode}-home-mobile.png`)});

    const routes = [
      ['/docs/site/intro/', true],
      ['/docs/installation/', true],
      ['/docs/site/components/', true],
      ['/components/melodee-api/', true],
      ['/releases/', true],
      ['/legacy/', true],
      ['/api-reference/', true],
      ['/blog/', false],
    ];
    for (const [route, requireH1] of routes) {
      const response = await page.goto(url(route), {waitUntil: 'load'});
      if (!response || response.status() !== 200) failures.push(`${route} returned ${response?.status()}`);
      await waitForHydration(page);
      if (!(await page.locator('main').first().isVisible())) failures.push(`${route} has no visible main content`);
      if (requireH1 && !(await page.locator('h1').first().isVisible())) failures.push(`${route} has no visible h1`);
    }
    await page.goto(url('/api-reference/'), {waitUntil: 'load'});
    await waitForHydration(page);
    const apiOperations = await page.locator('[data-openapi-operation]').count();
    if (apiOperations < 100) failures.push(`API reference rendered ${apiOperations} operations, expected at least 100`);

    const archiveHome = url('/legacy/archive/');
    const archiveResponse = await page.goto(archiveHome, {waitUntil: 'load'});
    if (!archiveResponse || archiveResponse.status() !== 200) failures.push(`/legacy/archive/ returned ${archiveResponse?.status()}`);
    const archive = await page.evaluate(() => {
      const banner = document.querySelector('[data-melodee-legacy-archive="1"]');
      const home = banner?.querySelector('a')?.getAttribute('href');
      return {
        banner: banner?.textContent ?? '',
        homeHref: home ? new URL(home, document.baseURI).pathname : '',
        robots: document.querySelector('meta[name="robots"]')?.getAttribute('content') ?? '',
        h1: document.querySelector('h1')?.innerText ?? '',
      };
    });
    if (!/Archived documentation/.test(archive.banner)) failures.push('legacy archive banner is missing or unclear');
    if (!/original C#\/\.NET Melodee/.test(archive.banner)) failures.push('legacy archive does not identify the original .NET implementation');
    if (!archive.h1) failures.push('legacy archive homepage has no h1');
    if (!/noindex/i.test(archive.robots)) failures.push('legacy archive is not marked noindex');
    const expectedHome = baseUrl;
    if (archive.homeHref !== expectedHome) failures.push(`legacy archive home link resolves to ${archive.homeHref}, expected ${expectedHome}`);
    await page.goto(url('/legacy/archive/installing/'), {waitUntil: 'load'});
    const installWarning = await page.locator('.melodee-legacy-warning').first().innerText().catch(() => '');
    if (!/Archived \.NET installation instructions/.test(installWarning)) failures.push('archived installation page lacks the legacy-only warning');
    const redirectResponse = await page.goto(url('/about/'), {waitUntil: 'load'});
    await page.waitForURL(/\/legacy\/archive\/about\/$/, {timeout: 20000}).catch(() => {});
    if (!/\/legacy\/archive\/about\/$/.test(new URL(page.url()).pathname)) failures.push(`historical /about/ did not reach the archive (${page.url()})`);
    if (!redirectResponse || redirectResponse.status() !== 200) failures.push('historical /about/ redirect did not load');
    const oldAsset = await page.request.get(url('/assets/css/main.css'));
    if (oldAsset.status() !== 200 || !(oldAsset.headers()['content-type'] ?? '').includes('text/css')) failures.push(`historical asset /assets/css/main.css was not preserved (${oldAsset.status()})`);
    await page.goto(url('/legacy/archive/search/?q=backup'), {waitUntil: 'load'});
    let archiveSearchResults = 0;
    try {
      await page.waitForSelector('#search-results li', {timeout: 20000});
      archiveSearchResults = await page.locator('#search-results li').count();
    } catch {
      failures.push('archived legacy search returned no results for "backup"');
    }

    await page.goto(url('/docs/site/architecture/'), {waitUntil: 'load'});
    await waitForHydration(page);
    let mermaidRendered = false;
    try {
      await page.waitForSelector('.docusaurus-mermaid-container svg', {timeout: 20000});
      mermaidRendered = true;
      const mermaidText = normalizeText(await page.locator('.docusaurus-mermaid-container').innerText());
      if (!/Edge|API|Browser/.test(mermaidText)) failures.push('Mermaid diagram text was not rendered');
    } catch {
      mermaidRendered = false;
      failures.push('Mermaid diagram did not render as SVG');
    }
    if (screenshotsDir) await page.screenshot({path: path.join(screenshotsDir, `${mode}-mermaid.png`)});

    await page.goto(url('/search/?q=installation'), {waitUntil: 'load'});
    await waitForHydration(page);
    try {
      await page.waitForSelector('article', {timeout: 20000});
    } catch {
      failures.push('local search returned no article results for "installation"');
    }
    const resultCount = await page.locator('article').count();
    if (resultCount === 0) failures.push('local search returned zero results');
    await page.goto(url('/search/?q=mql'), {waitUntil: 'load'});
    await waitForHydration(page);
    try {
      await page.waitForSelector('article', {timeout: 20000});
    } catch {
      failures.push('local search returned no results for imported component content (mql)');
    }
    const componentSearchResults = await page.locator('article').count();
    if (componentSearchResults === 0) failures.push('local search returned no results for imported component content (mql)');

    const expectedOg = mode === 'canonical' ? 'https://melodee.org/img/social-preview.png' : mode === 'preview' ? 'https://melodee-project.github.io/melodee/img/social-preview.png' : null;
    if (expectedOg && dark.ogImage !== expectedOg) failures.push(`social preview metadata is ${dark.ogImage}, expected ${expectedOg}`);
    for (const icon of ['icon32', 'appleTouch']) {
      if (!dark[icon].startsWith(baseUrl)) failures.push(`${icon} metadata does not use the deployment base path: ${dark[icon]}`);
    }
    const shouldNoIndex = mode !== 'canonical';
    if (shouldNoIndex && !/noindex/i.test(dark.robots)) failures.push(`${mode} build is not marked noindex`);
    if (!shouldNoIndex && /noindex/i.test(dark.robots)) failures.push('canonical build is marked noindex');

    const measured = {
      mode,
      home: {
        h1: normalizeText(dark.h1),
        logoAlt: dark.logoAlt,
        desktopGridColumns: dark.gridColumns,
        mobileGridColumns: mobile.gridColumns,
        darkBackground: dark.htmlBackground,
        lightBackground: light.htmlBackground,
        maxOverflow: Math.max(dark.overflow, mobile.overflow),
      },
      mermaidRendered,
      searchResults: resultCount,
      componentSearchResults,
      apiOperations,
      archive: {banner: /Archived documentation/.test(archive.banner), homeHref: archive.homeHref, installWarning: Boolean(installWarning), searchResults: archiveSearchResults},
      metadata: {ogImage: dark.ogImage, robots: dark.robots, icon32: dark.icon32, appleTouch: dark.appleTouch},
    };
    if (updateBaseline) {
      fs.writeFileSync(baselinePath, JSON.stringify({
        note: 'Generated by scripts/browser-check.mjs --update-baseline; review before committing.',
        home: measured.home,
        mermaidRendered: true,
      }, null, 2) + '\n');
    } else if (fs.existsSync(baselinePath)) {
      const baseline = readJson(baselinePath).home;
      for (const [key, expected] of Object.entries(baseline)) {
        const actual = measured.home[key];
        if (key === 'maxOverflow') {
          if (actual > expected + 1) failures.push(`visual regression ${key}: expected <=${expected}, got ${actual}`);
        } else if (actual !== expected) {
          failures.push(`visual regression ${key}: expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`);
        }
      }
    } else {
      failures.push(`visual baseline missing: ${baselinePath} (run with --update-baseline and review)`);
    }
    if (consoleErrors.length) failures.push(`browser console errors:\n${consoleErrors.join('\n')}`);
    if (badResponses.length) failures.push(`same-origin responses >=400:\n${badResponses.join('\n')}`);
    return {measured, failures};
  } finally {
    await context.close();
    await browser.close();
    await new Promise(resolve => server.close(resolve));
  }
}

async function main() {
  const args = process.argv.slice(2);
  let mode = process.env.MELODEE_WEBSITE_MODE || 'local';
  let screenshotsDir = null;
  let updateBaseline = false;
  for (let i = 0; i < args.length; i += 1) {
    if (args[i] === '--mode') mode = args[++i];
    else if (args[i] === '--screenshots') screenshotsDir = path.resolve(args[++i]);
    else if (args[i] === '--update-baseline') updateBaseline = true;
  }
  let result;
  try {
    result = await runBrowserCheck({mode, screenshotsDir, updateBaseline});
  } catch (error) {
    console.error(`FAIL: browser check could not run (${error.message}). Install a browser with: npx playwright install chromium`);
    process.exit(1);
  }
  if (result.failures.length) {
    for (const failure of result.failures) console.error(`FAIL: ${failure}`);
    process.exit(1);
  }
  console.log(`PASS: browser smoke/search/Mermaid/theme checks (${mode}); ${result.measured.searchResults} search results, ${result.measured.componentSearchResults} component search results, ${result.measured.apiOperations} API operations, archive banner and install warning; screenshots ${screenshotsDir ?? 'not requested'}.`);
}

if (process.argv[1] && path.resolve(process.argv[1]) === path.resolve(new URL(import.meta.url).pathname)) main();
