#!/usr/bin/env node
// Bounded accessibility pass over real, authenticated Admin/Auth UI journeys.
//
// This runs against an already-running disposable stack. It signs in with a
// magic link through Mailpit (the verified contact created by dev_browser.mjs),
// then records axe-core results, keyboard focus behaviour, dialog focus
// handling, 320 CSS px layout and both colour themes. It reports findings; it
// does not modify UI source and does not claim WCAG conformance from axe alone.
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';

const DISTRO = path.resolve(path.dirname(new URL(import.meta.url).pathname), '..');
const PLAYWRIGHT_DIR = process.env.DEV_PLAYWRIGHT_DIR ?? path.join(DISTRO, 'website');
const require = createRequire(path.join(PLAYWRIGHT_DIR, 'package.json'));
const { chromium } = require('playwright');

const origin = process.env.DEV_ORIGIN;
const mailpit = process.env.DEV_MAILPIT;
const evidenceDir = process.env.DEV_EVIDENCE_DIR ?? '';
const email = process.env.DEV_LOGIN_EMAIL ?? 'dev-verify@melodee.localhost';
const axePath = path.join(DISTRO, 'admin-ui/node_modules/axe-core/axe.min.js');
if (!origin) {
  console.error('DEV_ORIGIN is required');
  process.exit(2);
}
const checks = [];
const violations = [];
const report = { schema: 'melodee-a11y/1', origin, email, checks, violations, screenshots: [] };

function check(name, ok, detail = '') {
  checks.push({ name, ok, detail });
}
function shot(page, name) {
  if (!evidenceDir) return Promise.resolve();
  fs.mkdirSync(evidenceDir, { recursive: true });
  const file = path.join(evidenceDir, `${name}.png`);
  return page.screenshot({ path: file, fullPage: true }).then(() => report.screenshots.push(file));
}
const sleep = ms => new Promise(r => setTimeout(r, ms));

async function mailboxIds() {
  const listing = await fetch(`${mailpit}/api/v1/messages?limit=80`).then(r => r.json());
  return new Set((listing.messages ?? []).map(m => m.ID));
}
async function waitForMagicLink(before) {
  for (let attempt = 0; attempt < 120; attempt += 1) {
    await sleep(500);
    const listing = await fetch(`${mailpit}/api/v1/messages?limit=80`).then(r => r.json());
    for (const message of listing.messages ?? []) {
      if (before.has(message.ID)) continue;
      if (!(message.To ?? []).some(to => (to.Address ?? '').toLowerCase() === email)) continue;
      const detail = await fetch(`${mailpit}/api/v1/message/${message.ID}`).then(r => r.json());
      const body = `${detail.Text ?? ''}\n${detail.HTML ?? ''}`;
      const absolute = body.match(/(https?:\/\/[^"'\s<>]*\/auth\/magic-links\/confirm[^"'\s<>]*)/);
      if (absolute) return absolute[1].replaceAll('&amp;', '&');
      const token = body.match(/token=([A-Za-z0-9_-]{16,})/);
      if (token) return `${origin}/auth/magic-links/confirm?token=${token[1]}`;
    }
  }
  return null;
}

async function signIn(page) {
  await page.goto(`${origin}/auth/login`, { waitUntil: 'load' });
  await page.getByLabel(/Email address/i).fill(email);
  const before = await mailboxIds();
  await page.getByRole('button', { name: /send sign-in link/i }).click();
  await page.getByText(/If that address can sign in/i).waitFor({ timeout: 15000 });
  const link = await waitForMagicLink(before);
  if (!link) throw new Error('no sign-in mail arrived');
  await page.goto(link, { waitUntil: 'domcontentloaded' });
  await page.getByRole('button', { name: 'Sign in to Melodee' }).click();
  await page.waitForURL(/\/(admin\/|auth\/account)/, { timeout: 20000 });
  if (!new URL(page.url()).pathname.startsWith('/admin/')) {
    await page.goto(`${origin}/admin/`, { waitUntil: 'networkidle' });
  }
}

async function axe(page, name) {
  await page.addScriptTag({ content: fs.readFileSync(axePath, 'utf8') });
  const result = await page.evaluate(async () => {
    // eslint-disable-next-line no-undef
    return await axe.run(document, { runOnly: ['wcag2a', 'wcag2aa'] });
  });
  const serious = (result.violations ?? []).filter(v => ['serious', 'critical'].includes(v.impact));
  for (const violation of serious) {
    violations.push({
      page: name, id: violation.id, impact: violation.impact, help: violation.help,
      nodes: violation.nodes.slice(0, 5).map(n => n.target.join(' ')),
    });
  }
  check(`axe serious/critical violations on ${name}`,
    serious.length === 0,
    serious.length ? serious.map(v => `${v.id}: ${v.help}`).join(' | ').slice(0, 300)
      : `${result.violations?.length ?? 0} lesser violations`);
}

async function focusTrace(page, label) {
  const trace = [];
  for (let i = 0; i < 8; i += 1) {
    await page.keyboard.press('Tab');
    trace.push(await page.evaluate(() => {
      const element = document.activeElement;
      if (!element) return null;
      const style = getComputedStyle(element);
      return {
        tag: element.tagName.toLowerCase(),
        name: element.getAttribute('aria-label') || element.textContent?.trim().slice(0, 40) || '',
        outline: style.outlineStyle !== 'none' || style.boxShadow !== 'none',
      };
    }));
  }
  const visible = trace.filter(Boolean);
  check(`keyboard tab order reaches controls (${label})`, visible.length >= 5,
    visible.map(item => `${item.tag}:${item.name || '(icon)'}`).join(' > ').slice(0, 300));
  check(`focused controls expose a visible indicator (${label})`,
    visible.length > 0 && visible.every(item => item.outline),
    `${visible.filter(item => !item.outline).length} without outline/box-shadow`);
  return trace;
}

const browser = await chromium.launch({
  headless: true,
  ...(process.env.DEV_CERT_SPKI
    ? { args: [`--ignore-certificate-errors-spki-list=${process.env.DEV_CERT_SPKI}`] }
    : {}),
});
try {
  // The audit injects axe-core; bypass CSP for this disposable test context only.
  const context = await browser.newContext({ viewport: { width: 1440, height: 900 }, bypassCSP: true });
  const page = await context.newPage();
  await page.goto(`${origin}/auth/login`, { waitUntil: 'networkidle' });
  await axe(page, 'auth login (anonymous)');
  await shot(page, 'a11y-auth-login');

  await signIn(page);
  check('magic-link sign-in completed for the accessibility pass', true, page.url());
  await axe(page, 'admin dashboard');
  await shot(page, 'a11y-admin-dashboard');
  await focusTrace(page, 'admin dashboard');

  for (const route of ['/admin/library/tracks', '/admin/operations/jobs', '/admin/storage/volumes',
                       '/admin/access/accounts']) {
    await page.goto(`${origin}${route}`, { waitUntil: 'networkidle' });
    await axe(page, route);
    await focusTrace(page, route);
    await page.setViewportSize({ width: 320, height: 800 });
    await page.waitForTimeout(250);
    // Compare with the layout viewport width (includes the scrollbar gutter) so
    // a normal vertical scrollbar is not reported as horizontal overflow.
    const overflow = await page.evaluate(() =>
      Math.max(0, document.documentElement.scrollWidth - window.innerWidth));
    check(`no horizontal overflow at 320 CSS px (${route})`, overflow <= 1, `${overflow}px`);
    await page.setViewportSize({ width: 1440, height: 900 });
  }

  // Representative dialog: the safe "invite"/"create" form on Accounts, when
  // the current UI exposes it. Focus entry, Escape and focus restoration are
  // measured; an absent trigger is recorded as a finding, not a pass.
  await page.goto(`${origin}/admin/access/accounts`, { waitUntil: 'networkidle' });
  const trigger = page.getByRole('button', { name: /invite|add|create/i }).first();
  if (await trigger.count()) {
    const beforeFocus = await page.evaluate(() => document.activeElement?.tagName ?? '');
    await trigger.click();
    try {
      await page.getByRole('dialog').waitFor({ timeout: 5000 });
      const entry = await page.evaluate(() => {
        const dialog = document.querySelector('[role="dialog"]');
        return dialog ? dialog.contains(document.activeElement) : false;
      });
      check('dialog moves focus inside', entry, `before=${beforeFocus}`);
      await page.keyboard.press('Escape');
      await page.getByRole('dialog').waitFor({ state: 'detached', timeout: 5000 });
      const restored = await page.evaluate(() =>
        document.activeElement?.tagName === 'BUTTON');
      check('Escape closes the dialog and returns focus to a control', restored, '');
    } catch (error) {
      check('representative dialog opened', false, String(error).slice(0, 200));
    }
  } else {
    check('representative dialog trigger present on Accounts', false,
      'no invite/add/create button exposed; authenticated destructive/step-up dialogs were not exercised');
  }

  // Both themes on the dashboard; axe only, colour contrast is a WCAG AA check.
  for (const theme of ['light', 'dark']) {
    await page.emulateMedia({ colorScheme: theme });
    await page.goto(`${origin}/admin/`, { waitUntil: 'networkidle' });
    await axe(page, `admin dashboard (${theme})`);
    await shot(page, `a11y-dashboard-${theme}`);
  }
  await context.close();
} finally {
  await browser.close();
}
const failed = checks.filter(item => !item.ok);
report.summary = { total: checks.length, passed: checks.length - failed.length, failed: failed.length,
                   seriousOrCriticalViolations: violations.length };
if (evidenceDir) {
  fs.mkdirSync(evidenceDir, { recursive: true });
  fs.writeFileSync(path.join(evidenceDir, 'a11y-report.json'), JSON.stringify(report, null, 2));
}
console.log(JSON.stringify(report.summary));
console.log(`FAILED ${failed.length}/${checks.length}`);
for (const item of failed) console.log(`FAIL ${item.name} — ${item.detail}`);
process.exit(failed.length === 0 ? 0 : 1);
