#!/usr/bin/env node
// Issue a short-lived, listener-scoped automation credential through a real
// interactive magic-link session. Used by the disposable qualification stack to
// seed favorites, ratings, playlists and listening history; not an operator tool.
//
// Prints one JSON line: {"token": "...", "scopes": [...]}  (the token is a
// secret and must never be committed or logged elsewhere).
import path from 'node:path';
import { createRequire } from 'node:module';

const DISTRO = path.resolve(path.dirname(new URL(import.meta.url).pathname), '..');
const PLAYWRIGHT_DIR = process.env.DEV_PLAYWRIGHT_DIR ?? path.join(DISTRO, 'website');
const require = createRequire(path.join(PLAYWRIGHT_DIR, 'package.json'));
const { chromium } = require('playwright');

const origin = process.env.DEV_ORIGIN;
const mailpit = process.env.DEV_MAILPIT;
const email = process.env.DEV_LOGIN_EMAIL ?? 'dev-verify@melodee.localhost';
if (!origin || !mailpit) {
  console.error('DEV_ORIGIN and DEV_MAILPIT are required');
  process.exit(2);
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

const browser = await chromium.launch({
  headless: true,
  ...(process.env.DEV_CERT_SPKI
    ? { args: [`--ignore-certificate-errors-spki-list=${process.env.DEV_CERT_SPKI}`] }
    : {}),
});
try {
  const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
  const page = await context.newPage();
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
  let ratingStatus = null;
  if (process.env.DEV_RATE_TRACK) {
    ratingStatus = await page.evaluate(async (trackId) => {
      const cookies = Object.fromEntries(document.cookie.split('; ').filter(Boolean).map(part => {
        const index = part.indexOf('=');
        return [part.slice(0, index), part.slice(index + 1)];
      }));
      const response = await fetch(`/api/v1/tracks/${trackId}/rating`, {
        method: 'PUT', credentials: 'include',
        headers: { 'content-type': 'application/json', 'x-csrf-token': cookies.melodee_csrf ?? '' },
        body: JSON.stringify({ rating: 5 }),
      });
      return response.status;
    }, process.env.DEV_RATE_TRACK);
    if (ratingStatus !== 200 && ratingStatus !== 204) {
      throw new Error(`rating seed failed: HTTP ${ratingStatus}`);
    }
  }
  const scopes = ['catalog.read', 'catalog.favorite.write', 'listener.read', 'listener.write',
                  'playback.report', 'catalog.admin.read', 'catalog.admin.write'];
  const result = await page.evaluate(async (requested) => {
    const cookies = Object.fromEntries(document.cookie.split('; ').filter(Boolean).map(part => {
      const index = part.indexOf('=');
      return [part.slice(0, index), part.slice(index + 1)];
    }));
    const response = await fetch('/api/v1/auth/automation-tokens', {
      method: 'POST',
      credentials: 'include',
      headers: { 'content-type': 'application/json', 'x-csrf-token': cookies.melodee_csrf ?? '' },
      body: JSON.stringify({
        name: 'qualification-listener',
        purpose: 'disposable qualification listener-state seeding',
        expiresAtMillis: Date.now() + 60 * 60 * 1000,
        scopes: requested,
      }),
    });
    return { status: response.status, body: await response.json().catch(() => ({})) };
  }, scopes);
  if (result.status !== 201 && result.status !== 200) {
    throw new Error(`token issue failed: HTTP ${result.status} ${JSON.stringify(result.body).slice(0, 200)}`);
  }
  if (!result.body.token) throw new Error('token issue response has no token');
  console.log(JSON.stringify({ token: result.body.token, scopes: result.body.scopes ?? scopes,
                               ratingStatus }));
  await context.close();
} finally {
  await browser.close();
}
