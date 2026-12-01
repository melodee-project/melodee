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
    };
  });
}

export async function runBrowserCheck({mode = 'local', buildDir = path.join(site, 'build'), screenshotsDir = null, updateBaseline = false, baselinePath = path.join(site, 'scripts/visual-baseline.json')} = {}) {
  const {baseUrl} = siteSettings(mode);
  const {server, port} = await startServer(buildDir, baseUrl);
  const origin = `http://127.0.0.1:${port}`;
  const url = relative => `${origin}${baseUrl}${String(relative).replace(/^\//, '')}`;
  const browser = await chromium.launch({headless: true});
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
  console.log(`PASS: browser smoke/search/Mermaid/theme checks (${mode}); ${result.measured.searchResults} search results; screenshots ${screenshotsDir ?? 'not requested'}.`);
}

if (process.argv[1] && path.resolve(process.argv[1]) === path.resolve(new URL(import.meta.url).pathname)) main();
