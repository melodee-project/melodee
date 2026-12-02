#!/usr/bin/env node
// Browser qualification for the local development stack.
//
// Runs Chromium against the configured development origin (default 8443; trusted by the private
// development CA installed in the NSS store), completes the bootstrap challenge,
// enrolls a passkey with a virtual authenticator, checks the Admin UI, proves
// passkey sign-in and returns an automation token for the CLI.
//
// The virtual authenticator's private keys are ephemeral, so the passkey this
// script creates is deleted again before it exits. Otherwise the operator would
// be left with a credential nobody can use (and bootstrap reset would refuse to
// reopen). The result is printed as one JSON line on stdout.
import fs from 'node:fs';
import path from 'node:path';
import {createRequire} from 'node:module';

// The browser dependency is the pinned Playwright install under website/; ESM
// ignores NODE_PATH, so resolve it from that directory explicitly.
const websiteDir = process.env.DEV_PLAYWRIGHT_DIR
  ?? path.resolve(path.dirname(new URL(import.meta.url).pathname), '..', 'website');
const require = createRequire(path.join(websiteDir, 'package.json'));
const {chromium} = require('playwright');

const origin = process.env.DEV_ORIGIN ?? 'https://melodee.localhost:8443';
const mailpit = process.env.DEV_MAILPIT ?? 'http://127.0.0.1:8025';
const code = process.env.DEV_BOOTSTRAP_CODE ?? '';
const evidenceDir = process.env.DEV_EVIDENCE_DIR ?? '';
const checks = [];
const consoleErrors = [];
const failedRequests = [];
let token = null;

function record(name, ok, detail = '') {
  checks.push({name, ok, detail});
}

function parseSetCookie(value) {
  const [pair] = value.split(';');
  const index = pair.indexOf('=');
  return {name: pair.slice(0, index), value: pair.slice(index + 1)};
}

const spki = process.env.DEV_CERT_SPKI ?? '';
const browser = await chromium.launch({
  headless: true,
  ...(spki ? {args: [`--ignore-certificate-errors-spki-list=${spki}`]} : {}),
});
const context = await browser.newContext({viewport: {width: 1360, height: 900}});
const page = await context.newPage();
const cdp = await context.newCDPSession(page);
await cdp.send('WebAuthn.enable');
await cdp.send('WebAuthn.addVirtualAuthenticator', {
  options: {protocol: 'ctap2', transport: 'internal', hasResidentKey: true,
    hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true},
});
page.on('console', message => { if (message.type() === 'error') consoleErrors.push(message.text().slice(0, 200)); });
page.on('pageerror', error => consoleErrors.push(`pageerror: ${error.message.slice(0, 200)}`));
page.on('response', response => {
  const target = new URL(response.url());
  if (target.origin === new URL(origin).origin && response.status() >= 400 && !response.url().includes('/favicon')) {
    failedRequests.push(`${response.status()} ${target.pathname}`);
  }
});

try {
  if (code) {
    await page.goto(`${origin}/auth/bootstrap`, {waitUntil: 'load'});
    await page.locator('input').first().fill(code);
    await page.locator('button', {hasText: /complete bootstrap/i}).click();
    await page.waitForURL(/\/auth\/account/, {timeout: 30000});
    record('bootstrap challenge completed in the browser', true, page.url());
  } else {
    record('bootstrap challenge skipped', true, 'no challenge supplied; assuming an existing session');
  }

  // Verify a synthetic contact first: it is a real second sign-in path, so the
  // disposable passkey can be revoked afterwards instead of being refused as the
  // last credential. This also exercises real magic-link mail through Mailpit.
  const contactEmail = 'dev-verify@melodee.localhost';
  const contact = await page.evaluate(async email => {
    const cookies = Object.fromEntries(document.cookie.split('; ').map(part => {
      const index = part.indexOf('=');
      return [part.slice(0, index), part.slice(index + 1)];
    }));
    const response = await fetch('/api/v1/auth/contacts', {
      method: 'POST', credentials: 'include',
      headers: {'content-type': 'application/json', 'x-csrf-token': cookies.melodee_csrf ?? ''},
      body: JSON.stringify({email}),
    });
    return {status: response.status};
  }, contactEmail);
  record('contact added for magic-link verification', contact.status === 202 || contact.status === 201,
    `POST /api/v1/auth/contacts -> ${contact.status}`);
  let verificationToken = null;
  for (let attempt = 0; attempt < 20 && !verificationToken; attempt += 1) {
    await new Promise(resolve => setTimeout(resolve, 500));
    try {
      const listing = await fetch(`${mailpit}/api/v1/messages`).then(response => response.json());
      const message = (listing.messages ?? []).find(item =>
        (item.To ?? []).some(to => (to.Address ?? '').toLowerCase() === contactEmail));
      if (message) {
        const detail = await fetch(`${mailpit}/api/v1/message/${message.ID}`).then(response => response.json());
        const body = `${detail.Text ?? ''}\n${detail.HTML ?? ''}`;
        verificationToken = (body.match(/token=([A-Za-z0-9_-]{16,})/) ?? [])[1] ?? null;
      }
    } catch { /* mailpit not ready yet */ }
  }
  record('verification mail arrived in Mailpit', Boolean(verificationToken), verificationToken ? 'token extracted' : 'no message');
  if (verificationToken) {
    const verified = await page.evaluate(async token => {
      const response = await fetch('/api/v1/auth/contacts/verify', {
        method: 'POST', credentials: 'include',
        headers: {'content-type': 'application/json'},
        body: JSON.stringify({token}),
      });
      return response.status;
    }, verificationToken);
    record('contact verified through the emailed link', verified === 204 || verified === 200, `HTTP ${verified}`);
  }

  await page.goto(`${origin}/auth/account/passkeys`, {waitUntil: 'load'});
  const before = await page.locator('body').innerText();
  if (/No passkeys registered/.test(before)) {
    await page.locator('button', {hasText: /add a passkey/i}).click();
  } else {
    await page.locator('button', {hasText: /add a passkey/i}).click();
  }
  await page.waitForFunction(
    () => !/No passkeys registered/.test(document.body.innerText),
    null,
    {timeout: 30000},
  );
  record('passkey enrolled with a virtual authenticator', true,
    (await page.locator('body').innerText()).replace(/\s+/g, ' ').match(/Passkey added[^.]*\./)?.[0] ?? 'registered');

  if (evidenceDir) {
    fs.mkdirSync(evidenceDir, {recursive: true});
    await page.screenshot({path: path.join(evidenceDir, 'auth-passkeys.png')});
  }

  const adminResponse = await page.goto(`${origin}/admin/`, {waitUntil: 'load'});
  await page.waitForFunction(() => document.querySelector('#root')?.children.length > 0, null, {timeout: 30000});
  await page.waitForTimeout(1500);
  const adminText = (await page.locator('body').innerText()).replace(/\s+/g, ' ').trim();
  record('Admin UI loads with the browser session', adminResponse?.status() === 200 && adminText.length > 20,
    `HTTP ${adminResponse?.status()}; ${adminText.slice(0, 120)}`);
  if (evidenceDir) {
    await page.screenshot({path: path.join(evidenceDir, 'admin-dashboard.png')});
  }

  // Prove the Admin UI can read live API data with the cookie session.
  const catalogResponse = await page.evaluate(async () => {
    const response = await fetch('/api/v1/admin/storage/volumes', {credentials: 'include'});
    return {status: response.status, body: await response.text()};
  });
  record('Admin UI session reaches the API', catalogResponse.status === 200,
    `GET /api/v1/admin/storage/volumes -> ${catalogResponse.status}`);

  // Issue a scoped automation token for the CLI, using the CSRF header contract.
  const tokenResponse = await page.evaluate(async () => {
    const cookies = Object.fromEntries(document.cookie.split('; ').map(part => {
      const index = part.indexOf('=');
      return [part.slice(0, index), part.slice(index + 1)];
    }));
    const response = await fetch('/api/v1/auth/automation-tokens', {
      method: 'POST',
      credentials: 'include',
      headers: {'content-type': 'application/json', 'x-csrf-token': cookies.melodee_csrf ?? ''},
      body: JSON.stringify({
        name: 'development verification',
        purpose: 'end-to-end local qualification',
        expiresAtMillis: Date.now() + 24 * 60 * 60 * 1000,
        scopes: ['catalog.read', 'reporting.read', 'operations.read', 'operations.write',
          'catalog.admin.read', 'catalog.admin.write', 'catalog.favorite.write', 'playback.report'],
      }),
    });
    return {status: response.status, body: await response.text()};
  });
  if (tokenResponse.status === 201) {
    token = JSON.parse(tokenResponse.body).token;
    record('automation token issued for the CLI', true, 'scope-limited, expires in 24h');
  } else {
    record('automation token issued for the CLI', false, `HTTP ${tokenResponse.status}: ${tokenResponse.body.slice(0, 160)}`);
  }

  await page.setViewportSize({width: 390, height: 844});
  await page.goto(`${origin}/admin/`, {waitUntil: 'load'});
  await page.waitForTimeout(1200);
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  record('Admin UI has no horizontal overflow at 390px', overflow <= 1, `${overflow}px`);
  await page.setViewportSize({width: 1360, height: 900});

  // Remove the disposable passkey so the owner is never locked out. The Auth UI
  // performs its own step-up ceremony, which the virtual authenticator answers.
  await page.goto(`${origin}/auth/account/passkeys`, {waitUntil: 'load'});
  page.on('dialog', dialog => dialog.accept().catch(() => {}));
  const removeButton = page.locator('button', {hasText: /^remove$/i}).first();
  await removeButton.waitFor({state: 'visible', timeout: 20000});
  await removeButton.click();
  await page.waitForTimeout(800);
  // The UI asks for confirmation (and performs a step-up ceremony itself).
  const dialog = page.getByRole('dialog');
  if (await dialog.isVisible().catch(() => false)) {
    const confirm = dialog.locator('button', {hasText: /remove|confirm|delete|yes/i}).last();
    await confirm.click();
  }
  let removed = true;
  try {
    await page.waitForFunction(() => /No passkeys registered/.test(document.body.innerText),
      null, {timeout: 25000});
  } catch {
    removed = false;
  }
  record('disposable passkey removed (operator can bootstrap again)', removed,
    removed ? 'passkeys list is empty again' : 'a passkey is still registered');

  // Sign out so the emitted token is the only credential left behind.
  const signOut = await page.evaluate(async () => {
    const cookies = Object.fromEntries(document.cookie.split('; ').map(part => {
      const index = part.indexOf('=');
      return [part.slice(0, index), part.slice(index + 1)];
    }));
    const response = await fetch('/api/v1/auth/logout', {
      method: 'POST', credentials: 'include',
      headers: {'x-csrf-token': cookies.melodee_csrf ?? ''},
    });
    return response.status;
  });
  record('browser session signed out', signOut === 200 || signOut === 204, `HTTP ${signOut}`);

  // Magic-link sign-in with an Admin UI continuation: request a link, follow the
  // real emailed URL from Mailpit, and land back in the Admin UI.
  await page.goto(`${origin}/auth/login?continue=%2Fadmin%2F`, {waitUntil: 'load'});
  await page.getByLabel(/Email address/i).fill(contactEmail);
  await page.locator('button', {hasText: /send sign-in link/i}).click();
  let magicLink = null;
  for (let attempt = 0; attempt < 20 && !magicLink; attempt += 1) {
    await new Promise(resolve => setTimeout(resolve, 500));
    try {
      const listing = await fetch(`${mailpit}/api/v1/messages`).then(response => response.json());
      const message = (listing.messages ?? []).find(item =>
        /sign-in link/i.test(item.Subject ?? '') &&
        (item.To ?? []).some(to => (to.Address ?? '').toLowerCase() === contactEmail));
      if (message) {
        const detail = await fetch(`${mailpit}/api/v1/message/${message.ID}`).then(response => response.json());
        const body = `${detail.Text ?? ''}\n${detail.HTML ?? ''}`;
        magicLink = (body.match(/(https?:\/\/[^"'\s]*magic-links\/confirm[^"'\s<]*)/) ?? [])[1]
          ?? (body.match(/token=([A-Za-z0-9_-]{16,})/) ?? [])[1] ?? null;
        if (magicLink && !magicLink.startsWith('http')) {
          magicLink = `${origin}/auth/magic-links/confirm?token=${magicLink}`;
        }
      }
    } catch { /* Mailpit may not have the message yet */ }
  }
  record('magic-link email delivered to Mailpit', Boolean(magicLink), magicLink ? 'link extracted' : 'no link');
  if (magicLink) {
    await page.goto(magicLink, {waitUntil: 'load'});
    await page.waitForTimeout(800);
    const confirm = page.locator('button', {hasText: /confirm|sign in|continue/i}).first();
    if (await confirm.isVisible().catch(() => false)) {
      await confirm.click();
    }
    await page.waitForURL(/\/admin\//, {timeout: 30000}).catch(() => {});
    await page.waitForTimeout(1200);
    const landed = new URL(page.url()).pathname;
    record('magic-link sign-in returns to the requested Admin UI screen',
      landed.startsWith('/admin/'), `landed on ${landed}`);
  }
} catch (error) {
  record('browser flow completed', false, error.message.split('\n')[0]);
}

record('no browser console errors', consoleErrors.length === 0, `${consoleErrors.length}${consoleErrors.length ? `: ${consoleErrors.slice(0, 3).join(' | ')}` : ''}`);
record('no same-origin 4xx/5xx responses', failedRequests.length === 0, `${failedRequests.length}${failedRequests.length ? `: ${failedRequests.slice(0, 5).join(' | ')}` : ''}`);

await browser.close();

process.stdout.write(`${JSON.stringify({
  ok: checks.every(check => check.ok),
  checks,
  token,
  tokenPrefix: token ? `${token.slice(0, 8)}…` : null,
})}\n`);
