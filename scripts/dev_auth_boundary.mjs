#!/usr/bin/env node
// Real-browser qualification for the Melodee authentication entry experience.
//
// Runs Chromium against the already-running local development installation
// (HTTPS edge, API, PostgreSQL, Mailpit, Admin UI and Auth UI). It creates two
// clearly synthetic verification identities, drives magic-link and virtual
// passkey sign-in, verifies every protected route anonymously, the standalone
// boundary states, invalid continuations, revoked sessions, logout/Back, the
// API-unavailable retry path and light/dark rendering, then removes exactly the
// identities and credentials it created.
//
// Prerequisites: `./scripts/dev up`; Playwright installed under website/.
// Usage: node scripts/dev_auth_boundary.mjs
import { createRequire } from "node:module";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const DISTRO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const DEV_ENV_FILE =
  process.env.MELODEE_DEV_ENV_FILE ?? path.join(DISTRO, "dev/dev.env");
const devSettings = fs.existsSync(DEV_ENV_FILE)
  ? Object.fromEntries(
      fs
        .readFileSync(DEV_ENV_FILE, "utf8")
        .split("\n")
        .map((line) => line.trim())
        .filter((line) => line && !line.startsWith("#") && line.includes("="))
        .map((line) => [
          line.slice(0, line.indexOf("=")),
          line.slice(line.indexOf("=") + 1),
        ]),
    )
  : {};
const PROJECT =
  process.env.MELODEE_DEV_PROJECT ??
  devSettings.COMPOSE_PROJECT_NAME ??
  "melodee-dev";
const PG_CONTAINER = `${PROJECT}-postgres-1`;
const PLAYWRIGHT_DIR =
  process.env.DEV_PLAYWRIGHT_DIR ?? path.join(DISTRO, "website");
const require = createRequire(path.join(PLAYWRIGHT_DIR, "package.json"));
const { chromium } = require("playwright");

const EDGE_PORT =
  process.env.MELODEE_DEV_EDGE_PORT ??
  devSettings.MELODEE_DEV_EDGE_PORT ??
  "8443";
const ADMIN_ORIGIN =
  process.env.DEV_ORIGIN ??
  `https://${devSettings.MELODEE_DEV_HOSTNAME ?? "melodee.localhost"}:${EDGE_PORT}`;
const ADMIN_EVIDENCE =
  process.env.DEV_ADMIN_EVIDENCE ??
  path.resolve(DISTRO, "admin-ui/design/evidence/auth-boundary");
const AUTH_EVIDENCE =
  process.env.DEV_AUTH_EVIDENCE ??
  path.resolve(DISTRO, "auth-ui/design/evidence/auth-boundary");
const MAILPIT =
  process.env.DEV_MAILPIT ??
  `http://127.0.0.1:${devSettings.MELODEE_DEV_MAILPIT_PORT ?? "8025"}`;
const ADMIN_EMAIL = "boundary-admin@melodee.localhost";
const NONADMIN_EMAIL = "boundary-nonadmin@melodee.localhost";
const NONADMIN_ID = "99999999-9999-4999-8999-999999999999";

function psql(sql) {
  return execSync(
    `docker exec ${PG_CONTAINER} psql -U melodee -d melodee -v ON_ERROR_STOP=1 -c "${sql}"`,
    { stdio: "ignore" },
  );
}

fs.mkdirSync(ADMIN_EVIDENCE, { recursive: true });
fs.mkdirSync(AUTH_EVIDENCE, { recursive: true });

// Two synthetic verification identities. The non-admin proves the standalone
// Access Denied boundary; the second admin contact avoids reusing the operator's
// own sign-in budget during repeated qualification runs. Both are removed at the
// end. No existing account, contact or session is modified.
psql(
  `insert into account (public_id, display_name, status) values ('${NONADMIN_ID}','Boundary Non-Admin','active') on conflict (public_id) do nothing; ` +
    `insert into auth_contact (public_id, account_id, kind, address, verified_at) ` +
    `select gen_random_uuid(), id, 'email', 'boundary-nonadmin@melodee.localhost', now() from account where public_id='${NONADMIN_ID}' on conflict do nothing; ` +
    `insert into auth_contact (public_id, account_id, kind, address, verified_at) ` +
    `select gen_random_uuid(), id, 'email', 'boundary-admin@melodee.localhost', now() from account where display_name='Administrator' order by id limit 1 on conflict do nothing;`,
);

const report = {
  capturedAt: new Date().toISOString(),
  origin: ADMIN_ORIGIN,
  checks: [],
  screenshots: [],
  adminAccountRequests: [],
  adminAccountShellSeen: false,
  nonAdmin: {},
};
function check(name, ok, detail = "") {
  report.checks.push({ name, ok, detail });
  console.log(`${ok ? "PASS" : "FAIL"} ${name}${detail ? ` — ${detail}` : ""}`);
}
function shot(page, dir, name) {
  fs.mkdirSync(dir, { recursive: true });
  const file = path.join(dir, `${name}.png`);
  return page.screenshot({ path: file, fullPage: true }).then(() => {
    report.screenshots.push(file);
  });
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// The composed edge deliberately rate-limits anonymous authentication requests
// (SEC-11). Qualification must exercise the real policy, so pace navigations
// instead of weakening it; the protected-route sweep otherwise self-throttles.
const PACING_MS = Number(process.env.DEV_AUTH_PACING_MS ?? 650);
function pace(page) {
  const original = page.goto.bind(page);
  page.goto = async (...args) => {
    await sleep(PACING_MS);
    return original(...args);
  };
  return page;
}
async function pacedContext(options) {
  const context = await browser.newContext(options);
  const original = context.newPage.bind(context);
  context.newPage = async () => pace(await original());
  return context;
}

function compose(args) {
  const composeFile =
    process.env.MELODEE_DEV_COMPOSE_FILE ?? `${DISTRO}/compose.dev.yaml`;
  const extra = Array.isArray(args)
    ? args
    : String(args).trim().split(/\s+/).filter(Boolean);
  return execFileSync(
    "docker",
    ["compose", "-f", composeFile, "--env-file", DEV_ENV_FILE, "-p", PROJECT, ...extra],
    { cwd: DISTRO, stdio: "ignore" },
  );
}

async function mailboxIds() {
  const listing = await fetch(`${MAILPIT}/api/v1/messages?limit=80`).then((r) =>
    r.json(),
  );
  return new Set((listing.messages ?? []).map((m) => m.ID));
}
async function waitForMail(email, before) {
  for (let attempt = 0; attempt < 180; attempt += 1) {
    await sleep(500);
    const listing = await fetch(`${MAILPIT}/api/v1/messages?limit=80`).then(
      (r) => r.json(),
    );
    for (const message of listing.messages ?? []) {
      if (before.has(message.ID)) continue;
      if (
        !(message.To ?? []).some(
          (to) => (to.Address ?? "").toLowerCase() === email,
        )
      )
        continue;
      const detail = await fetch(
        `${MAILPIT}/api/v1/message/${message.ID}`,
      ).then((r) => r.json());
      const body = `${detail.Text ?? ""}\n${detail.HTML ?? ""}`;
      const absolute = body.match(
        /(https?:\/\/[^"'\s<>]*\/auth\/magic-links\/confirm[^"'\s<>]*)/,
      );
      if (absolute) return absolute[1].replaceAll("&amp;", "&");
      const token = body.match(/token=([A-Za-z0-9_-]{16,})/);
      if (token)
        return `${ADMIN_ORIGIN}/auth/magic-links/confirm?token=${token[1]}`;
    }
  }
  return null;
}

async function requestMagicLink(page, email) {
  await page.getByLabel(/Email address/i).fill(email);
  const before = await mailboxIds();
  await page.getByRole("button", { name: /send sign-in link/i }).click();
  await page
    .getByText(/If that address can sign in/i)
    .waitFor({ timeout: 15000 });
  const link = await waitForMail(email, before);
  if (!link) throw new Error(`no sign-in mail for ${email}`);
  return link;
}

async function confirmMagicLink(page, link) {
  await page.goto(link, { waitUntil: "domcontentloaded" });
  await page
    .getByRole("button", { name: "Sign in to Melodee" })
    .waitFor({ timeout: 15000 });
  await page.getByRole("button", { name: "Sign in to Melodee" }).click();
}

async function api(page, url, init = {}) {
  return page.evaluate(
    async ({ url, init }) => {
      const cookies = Object.fromEntries(
        document.cookie
          .split("; ")
          .filter(Boolean)
          .map((part) => {
            const i = part.indexOf("=");
            return [part.slice(0, i), part.slice(i + 1)];
          }),
      );
      const headers = { ...(init.headers ?? {}) };
      if (init.method && init.method !== "GET")
        headers["x-csrf-token"] = cookies.melodee_csrf ?? "";
      if (init.body) headers["content-type"] = "application/json";
      const response = await fetch(url, {
        ...init,
        headers,
        credentials: "include",
      });
      const text = await response.text();
      return { status: response.status, body: text };
    },
    { url, init },
  );
}

async function signOut(page) {
  const result = await api(page, "/api/v1/auth/logout", { method: "POST" });
  return result.status;
}

async function setTheme(page, theme) {
  await page.emulateMedia({ colorScheme: theme });
  await page.waitForTimeout(250);
}

const browser = await chromium.launch({
  headless: true,
  ...(process.env.DEV_CERT_SPKI
    ? {
        args: [
          `--ignore-certificate-errors-spki-list=${process.env.DEV_CERT_SPKI}`,
        ],
      }
    : {}),
});

// ---------------------------------------------------------------------------
// 1. Anonymous direct navigation to every protected administration route.
// ---------------------------------------------------------------------------
const protectedRoutes = [
  "/",
  "/search",
  "/library/tracks",
  "/library/tracks/11111111-1111-4111-8111-111111111111",
  "/library/tracks/11111111-1111-4111-8111-111111111111/quality",
  "/library/artists",
  "/library/artists/22222222-2222-4222-8222-222222222222",
  "/library/releases",
  "/library/releases/virtual",
  "/library/releases/33333333-3333-4333-8333-333333333333",
  "/corrections/locks/track/44444444-4444-4444-8444-444444444444",
  "/corrections/reviews",
  "/corrections/reviews/55555555-5555-4555-8555-555555555555",
  "/corrections/merge",
  "/corrections/split",
  "/corrections/transfer",
  "/ingest/inbound",
  "/ingest/new",
  "/ingest/normalize",
  "/operations/jobs",
  "/operations/jobs/66666666-6666-4666-8666-666666666666",
  "/operations/job-controls",
  "/operations/schedules",
  "/operations/schedules/new",
  "/operations/schedules/77777777-7777-4777-8777-777777777777",
  "/storage/volumes",
  "/storage/volumes/88888888-8888-4888-8888-888888888888",
  "/storage/assets",
  "/storage/assets/99999999-9999-4999-8999-999999999999",
  "/library/artwork/maintenance",
  "/library/artwork/track/aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
  "/reports/catalog",
  "/reports/storage",
  "/reports/providers",
  "/reports/jobs",
  "/reports/quality",
  "/reports/ingestion",
  "/reports/snapshots",
  "/reports/snapshots/bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
  "/access/accounts",
  "/access/accounts/cccccccc-cccc-4ccc-8ccc-cccccccccccc",
  "/access/devices",
  "/access/compatibility",
  "/integrations/automation",
  "/integrations/automation/new",
  "/integrations/credentials/dddddddd-dddd-4ddd-8ddd-dddddddddddd",
  "/integrations/providers",
  "/system/notifications",
  "/settings/notifications",
  "/system/legacy",
  "/system/legacy/reconcile",
  "/system/status",
  "/settings/appearance",
  "/does-not-exist",
];

{
  const context = await pacedContext({
    viewport: { width: 1440, height: 1080 },
  });
  await context.addInitScript(() => {
    if (!location.pathname.startsWith("/admin/")) return;
    const observe = () => {
      if (document.querySelector("header.shell-header")) {
        localStorage.setItem("melodee-boundary-shell-seen", "1");
      }
    };
    const start = () => {
      if (!document.documentElement) {
        setTimeout(start, 0);
        return;
      }
      new MutationObserver(observe).observe(document.documentElement, {
        childList: true,
        subtree: true,
      });
      observe();
    };
    start();
  });
  const page = await context.newPage();
  let adminReads = [];
  const failures = [];
  page.on("request", (request) => {
    const url = new URL(request.url());
    if (url.pathname.startsWith("/api/v1/admin/"))
      adminReads.push(url.pathname);
  });
  page.on("pageerror", (error) => failures.push(error.message));

  for (const route of protectedRoutes) {
    await page
      .evaluate(() => localStorage.removeItem("melodee-boundary-shell-seen"))
      .catch(() => {});
    adminReads = [];
    const expected =
      route === "/does-not-exist"
        ? "/admin/"
        : `/admin${route === "/" ? "/" : route}`;
    await page.goto(`${ADMIN_ORIGIN}/admin${route}`, {
      waitUntil: "domcontentloaded",
    });
    let url;
    try {
      await page.waitForURL(/\/auth\/login\?continue=/, { timeout: 15000 });
      url = new URL(page.url());
    } catch {
      check(
        `anonymous route ${route}`,
        false,
        `did not redirect; landed ${page.url()}`,
      );
      continue;
    }
    const continuation = url.searchParams.get("continue");
    const shellSeen = await page
      .evaluate(() => localStorage.getItem("melodee-boundary-shell-seen"))
      .catch(() => null);
    if (continuation !== expected) {
      check(
        `anonymous route ${route}`,
        false,
        `continuation ${JSON.stringify(continuation)} != ${JSON.stringify(expected)}`,
      );
      continue;
    }
    if (adminReads.length > 0) {
      check(
        `anonymous route ${route}`,
        false,
        `protected reads ${adminReads.join(",")}`,
      );
      continue;
    }
    if (shellSeen === "1") {
      check(
        `anonymous route ${route}`,
        false,
        "administration shell rendered before redirect",
      );
      continue;
    }
    check(`anonymous route ${route}`, true, `-> ${continuation}`);
  }
  await page
    .evaluate(() => localStorage.removeItem("melodee-boundary-shell-seen"))
    .catch(() => {});
  check(
    "anonymous sweep produced no uncaught page errors",
    failures.length === 0,
    failures.join(" | ").slice(0, 200),
  );
  await context.close();
}

// ---------------------------------------------------------------------------
// 2. Redirect screen, auth login branding and invalid continuations.
// ---------------------------------------------------------------------------
{
  const context = await pacedContext({
    viewport: { width: 1440, height: 1080 },
  });
  const page = await context.newPage();
  const externalRequests = [];
  const ownHost = new URL(ADMIN_ORIGIN).hostname;
  page.on("request", (request) => {
    const host = new URL(request.url()).hostname;
    if (host !== ownHost && host !== "127.0.0.1" && host !== "localhost") {
      externalRequests.push(request.url());
    }
  });
  for (const theme of ["light", "dark"]) {
    await setTheme(page, theme);
    await page.goto(
      `${ADMIN_ORIGIN}/admin/library/tracks?tab=quality&utm_source=mail&gclid=x`,
      {
        waitUntil: "domcontentloaded",
      },
    );
    await page
      .getByText("Taking you to secure sign-in")
      .waitFor({ timeout: 5000 });
    check(
      `redirect screen has no shell (${theme})`,
      (await page.locator("header.shell-header").count()) === 0,
    );
    await shot(page, ADMIN_EVIDENCE, `admin-redirect-${theme}`);
    await page.waitForURL(/\/auth\/login\?continue=/, { timeout: 15000 });
    const continuation = new URL(page.url()).searchParams.get("continue");
    check(
      `redirect continuation sanitized (${theme})`,
      continuation === "/admin/library/tracks?tab=quality",
      String(continuation),
    );
    check(
      `redirect never rendered shell (${theme})`,
      (await page.locator("header.shell-header").count()) === 0,
    );
    await page
      .getByRole("heading", { name: "Sign in to Melodee" })
      .waitFor({ timeout: 15000 });
    check(
      `brand badge present (${theme})`,
      (await page.locator('img[src*="melodee-circular-badge"]').count()) > 0,
    );
    const body = await page.locator("body").innerText();
    check(
      "only enabled methods are shown",
      body.includes("Sign in with email") &&
        body.includes("Sign in with a passkey") &&
        !body.includes("Continue with Google"),
    );
    check(
      "ordinary sign-in hides internal architecture",
      !/Auth UI|API contract|supported API|session cookie|capabilities/i.test(
        body,
      ),
    );
    await shot(page, AUTH_EVIDENCE, `auth-login-${theme}`);
  }
  check(
    "no external requests from invalid/valid continuation handling",
    externalRequests.length === 0,
    externalRequests.join(","),
  );

  for (const [candidate, expected] of [
    ["https://evil.example/steal", null],
    ["//evil.example/steal", null],
    ["/admin/../auth/login", null],
    ["/admin/not-a-route", null],
    ["/auth/device?x=1", null],
    [
      "/admin/library/tracks?utm_source=mail&q=tidal",
      "/admin/library/tracks?q=tidal",
    ],
  ]) {
    await page.evaluate(() =>
      sessionStorage.removeItem("melodee.auth.continuation"),
    );
    await page.goto(
      `${ADMIN_ORIGIN}/auth/login?continue=${encodeURIComponent(candidate)}`,
      {
        waitUntil: "domcontentloaded",
      },
    );
    await page
      .getByRole("heading", { name: "Sign in to Melodee" })
      .waitFor({ timeout: 15000 });
    const stored = await page.evaluate(() =>
      sessionStorage.getItem("melodee.auth.continuation"),
    );
    check(
      `continuation validation ${candidate}`,
      stored === expected,
      JSON.stringify(stored),
    );
  }
  await context.close();
}

// ---------------------------------------------------------------------------
// 3. Magic-link sign-in returns to the intended admin route and query.
// ---------------------------------------------------------------------------
let enrolledPasskeyIds = [];
let context = await pacedContext({ viewport: { width: 1440, height: 1080 } });
let page = await context.newPage();
const adminRequestsAfterAuth = [];
page.on("request", (request) => {
  const url = new URL(request.url());
  if (
    url.pathname.startsWith("/api/v1/") &&
    !url.pathname.startsWith("/api/v1/auth/") &&
    !url.pathname.startsWith("/api/v1/public/")
  )
    adminRequestsAfterAuth.push(url.pathname);
});
{
  await page.goto(
    `${ADMIN_ORIGIN}/admin/library/tracks?tab=quality&utm_source=mail`,
    { waitUntil: "domcontentloaded" },
  );
  await page.waitForURL(/\/auth\/login\?continue=/, { timeout: 15000 });
  const link = await requestMagicLink(page, ADMIN_EMAIL);
  await confirmMagicLink(page, link);
  await page.waitForURL(/\/admin\/library\/tracks\?tab=quality$/, {
    timeout: 30000,
  });
  await page.getByRole("heading", { level: 1 }).waitFor({ timeout: 20000 });
  check(
    "magic-link sign-in returns to intended route and query",
    new URL(page.url()).pathname + new URL(page.url()).search ===
      "/admin/library/tracks?tab=quality",
    page.url(),
  );
  check(
    "magic-link sign-in returned without tracking parameter",
    !page.url().includes("utm_source"),
  );
  // The shell heading can render a frame before the first data read; wait for
  // the authorized request instead of racing it.
  if (adminRequestsAfterAuth.length === 0) {
    await page
      .waitForResponse(
        (response) =>
          response.url().includes("/api/v1/") && response.status() === 200,
        { timeout: 15000 },
      )
      .catch(() => {});
  }
  check(
    "administration data requests start only after authorization",
    adminRequestsAfterAuth.length > 0,
    `${adminRequestsAfterAuth.length} reads`,
  );
  await page.reload({ waitUntil: "domcontentloaded" });
  await page.getByRole("heading", { level: 1 }).waitFor({ timeout: 20000 });
  check(
    "authorized reload keeps the shell",
    (await page.locator("header.shell-header").count()) === 1,
  );
  await shot(page, ADMIN_EVIDENCE, "admin-dashboard");
}

// ---------------------------------------------------------------------------
// 4. Loading state (bounded real request delay).
// ---------------------------------------------------------------------------
{
  await page.route("**/api/v1/capabilities", async (route) => {
    await sleep(1800);
    await route.continue();
  });
  for (const theme of ["light", "dark"]) {
    await setTheme(page, theme);
    await page.goto(`${ADMIN_ORIGIN}/admin/`, {
      waitUntil: "domcontentloaded",
    });
    await page.getByText("Verifying your session").waitFor({ timeout: 8000 });
    check(
      `loading state has no shell (${theme})`,
      (await page.locator("header.shell-header").count()) === 0,
    );
    await shot(page, ADMIN_EVIDENCE, `admin-loading-${theme}`);
    await page.getByRole("heading", { level: 1 }).waitFor({ timeout: 20000 });
  }
  await page.unroute("**/api/v1/capabilities");
}

// ---------------------------------------------------------------------------
// 5. Passkey enrollment and passkey sign-in return.
// ---------------------------------------------------------------------------
{
  const cdp = await context.newCDPSession(page);
  await cdp.send("WebAuthn.enable");
  await cdp.send("WebAuthn.addVirtualAuthenticator", {
    options: {
      protocol: "ctap2",
      transport: "internal",
      hasResidentKey: true,
      hasUserVerification: true,
      isUserVerified: true,
      automaticPresenceSimulation: true,
    },
  });
  const passkeysBefore = JSON.parse(
    (await api(page, "/api/v1/auth/passkeys")).body,
  );
  const beforeIds = new Set(passkeysBefore.map((passkey) => passkey.id));
  await page.goto(`${ADMIN_ORIGIN}/auth/account/passkeys`, {
    waitUntil: "domcontentloaded",
  });
  const before = await page.locator("body").innerText();
  await page.getByRole("button", { name: /add a passkey/i }).click();
  if (/No passkeys registered/.test(before)) {
    // The click opened the enrollment flow; the virtual authenticator answers it.
  }
  await page.waitForFunction(
    () => !/No passkeys registered/.test(document.body.innerText),
    null,
    { timeout: 30000 },
  );
  const passkeysAfter = JSON.parse(
    (await api(page, "/api/v1/auth/passkeys")).body,
  );
  enrolledPasskeyIds = passkeysAfter
    .map((passkey) => passkey.id)
    .filter((id) => !beforeIds.has(id));
  check(
    "passkey enrolled with virtual authenticator",
    enrolledPasskeyIds.length === 1,
    enrolledPasskeyIds.join(","),
  );

  const logoutStatus = await signOut(page);
  check(
    "passkey test session signed out",
    logoutStatus === 204 || logoutStatus === 200,
    `HTTP ${logoutStatus}`,
  );

  await page.goto(
    `${ADMIN_ORIGIN}/auth/login?continue=${encodeURIComponent("/admin/operations/jobs?state=queued")}`,
    { waitUntil: "domcontentloaded" },
  );
  await page.getByRole("button", { name: "Sign in with a passkey" }).click();
  await page.waitForURL(/\/admin\/operations\/jobs\?state=queued$/, {
    timeout: 30000,
  });
  await page.getByRole("heading", { level: 1 }).waitFor({ timeout: 20000 });
  check(
    "passkey sign-in returns to intended route and query",
    page.url().endsWith("/admin/operations/jobs?state=queued"),
    page.url(),
  );
}

// ---------------------------------------------------------------------------
// 6. Expired / revoked session.
// ---------------------------------------------------------------------------
{
  const sessionsResult = await api(page, "/api/v1/auth/sessions");
  let currentId = null;
  try {
    const sessions = JSON.parse(sessionsResult.body);
    currentId = sessions.find((session) => session.current)?.id ?? null;
  } catch {}
  if (!currentId) {
    check(
      "revoked-session setup found current session",
      false,
      sessionsResult.body.slice(0, 160),
    );
  } else {
    const revoke = await api(
      page,
      `/api/v1/auth/sessions/${encodeURIComponent(currentId)}`,
      { method: "DELETE" },
    );
    check(
      "current session revoked by the API",
      revoke.status === 200 || revoke.status === 204,
      `HTTP ${revoke.status}`,
    );
    await page.goto(`${ADMIN_ORIGIN}/admin/library/tracks`, {
      waitUntil: "domcontentloaded",
    });
    await page.waitForURL(/\/auth\/login\?continue=/, { timeout: 20000 });
    check(
      "revoked session redirects to Auth UI",
      new URL(page.url()).searchParams.get("continue") ===
        "/admin/library/tracks",
      page.url(),
    );
    check(
      "revoked session leaves no shell",
      (await page.locator("header.shell-header").count()) === 0,
    );
  }
}

// Re-authenticate for the outage test.
{
  const link = await requestMagicLink(page, ADMIN_EMAIL);
  await confirmMagicLink(page, link);
  await page.waitForURL(/\/admin/, { timeout: 30000 });
  await page.getByRole("heading", { level: 1 }).waitFor({ timeout: 20000 });
}

// ---------------------------------------------------------------------------
// 7. API unavailable + retry.
// ---------------------------------------------------------------------------
{
  compose("stop api");
  await sleep(1200);
  for (const theme of ["light", "dark"]) {
    await setTheme(page, theme);
    await page.goto(`${ADMIN_ORIGIN}/admin/library/tracks`, {
      waitUntil: "domcontentloaded",
    });
    await page
      .getByRole("heading", {
        name: "Administration is temporarily unavailable",
      })
      .waitFor({ timeout: 20000 });
    check(
      `API-unavailable state has no shell (${theme})`,
      (await page.locator("header.shell-header").count()) === 0,
    );
    await shot(page, ADMIN_EVIDENCE, `admin-unavailable-${theme}`);
  }
  compose("start api");
  let ready = false;
  for (let attempt = 0; attempt < 60; attempt += 1) {
    try {
      execSync(
        `curl -sk --max-time 3 ${ADMIN_ORIGIN}/readyz -H 'Host: melodee.localhost'`,
        { stdio: "ignore" },
      );
      ready = true;
      break;
    } catch {}
    await sleep(1000);
  }
  check("API restarted for retry", ready);
  await sleep(1500);
  await setTheme(page, "light");
  await page.getByRole("button", { name: "Retry connection" }).click();
  await page.locator("header.shell-header").waitFor({ timeout: 45000 });
  check(
    "retry restores the administration shell",
    (await page.locator("header.shell-header").count()) === 1,
  );
}

// ---------------------------------------------------------------------------
// 8. Authenticated non-administrator access denial.
// ---------------------------------------------------------------------------
{
  const nonAdminContext = await pacedContext({
    viewport: { width: 1440, height: 1080 },
  });
  const nonAdminPage = await nonAdminContext.newPage();
  const probeRequests = [];
  nonAdminPage.on("response", (response) => {
    const url = new URL(response.url());
    if (url.pathname.startsWith("/api/v1/admin/")) {
      probeRequests.push({ path: url.pathname, status: response.status() });
    }
  });
  await nonAdminPage.goto(`${ADMIN_ORIGIN}/admin/access/accounts`, {
    waitUntil: "domcontentloaded",
  });
  await nonAdminPage.waitForURL(/\/auth\/login\?continue=/, { timeout: 15000 });
  const link = await requestMagicLink(nonAdminPage, NONADMIN_EMAIL);
  await confirmMagicLink(nonAdminPage, link);
  await nonAdminPage.waitForURL(/\/admin\/access\/accounts$/, {
    timeout: 30000,
  });
  await nonAdminPage
    .getByRole("heading", { name: "Administration access is not enabled" })
    .waitFor({ timeout: 20000 });
  check("authenticated non-administrator sees Access Denied", true);
  check(
    "Access Denied has no administration shell",
    (await nonAdminPage.locator("header.shell-header").count()) === 0,
  );
  check(
    "Access Denied has no administration navigation",
    (await nonAdminPage
      .getByRole("navigation", { name: "Administration" })
      .count()) === 0,
  );
  const probePaths = new Set([
    "/api/v1/admin/job-controls",
    "/api/v1/admin/reviews",
    "/api/v1/admin/storage/volumes",
    "/api/v1/admin/reports/snapshots",
    "/api/v1/admin/accounts",
  ]);
  const unexpected = probeRequests.filter((item) => !probePaths.has(item.path));
  const allDenied = probeRequests
    .filter((item) => probePaths.has(item.path))
    .every((item) => item.status === 403);
  check(
    "non-administrator made no page data reads",
    unexpected.length === 0,
    unexpected.map((item) => `${item.status} ${item.path}`).join(","),
  );
  check(
    "all authorization probes were denied by the API",
    allDenied,
    probeRequests.map((item) => `${item.status} ${item.path}`).join(","),
  );
  report.nonAdmin = { probeRequests };
  for (const theme of ["light", "dark"]) {
    await setTheme(nonAdminPage, theme);
    await shot(nonAdminPage, ADMIN_EVIDENCE, `admin-access-denied-${theme}`);
  }
  const logoutStatus = await signOut(nonAdminPage);
  check(
    "non-administrator signed out",
    logoutStatus === 204 || logoutStatus === 200,
    `HTTP ${logoutStatus}`,
  );
  await nonAdminContext.close();
}

// ---------------------------------------------------------------------------
// 9. Fresh-installation bootstrap experience (capability state only; no DB change).
// ---------------------------------------------------------------------------
{
  const bootstrapContext = await pacedContext({
    viewport: { width: 1440, height: 1080 },
  });
  const bootstrapPage = await bootstrapContext.newPage();
  await bootstrapPage.route("**/api/v1/auth/capabilities", (route) =>
    route.fulfill({
      status: 200,
      contentType: "application/json",
      body: JSON.stringify({
        magicLink: { enabled: true },
        recovery: { enabled: true },
        passkey: {
          enabled: true,
          rpId: "melodee.localhost",
          origin: ADMIN_ORIGIN,
          protectedStorageWritable: true,
        },
        google: { enabled: false, browserReturnUrl: null },
        browserSessions: true,
        bootstrap: "pending",
      }),
    }),
  );
  await bootstrapPage.goto(`${ADMIN_ORIGIN}/admin/`, {
    waitUntil: "domcontentloaded",
  });
  await bootstrapPage.waitForURL(/\/auth\/bootstrap\?continue=/, {
    timeout: 20000,
  });
  check(
    "pending installation is sent to setup, not the admin shell",
    new URL(bootstrapPage.url()).searchParams.get("continue") === "/admin/",
    bootstrapPage.url(),
  );
  check(
    "pending installation never renders the shell",
    (await bootstrapPage.locator("header.shell-header").count()) === 0,
  );
  await bootstrapPage
    .getByRole("heading", { name: "Set up this Melodee installation" })
    .waitFor({ timeout: 20000 });
  for (const theme of ["light", "dark"]) {
    await setTheme(bootstrapPage, theme);
    await shot(bootstrapPage, AUTH_EVIDENCE, `auth-bootstrap-${theme}`);
  }
  await bootstrapContext.close();
}

// ---------------------------------------------------------------------------
// 10. Remove the disposable passkey and synthetic non-admin account.
// ---------------------------------------------------------------------------
{
  let removedAll = true;
  for (const passkeyId of enrolledPasskeyIds) {
    const removed = await api(
      page,
      `/api/v1/auth/passkeys/${encodeURIComponent(passkeyId)}`,
      { method: "DELETE" },
    );
    if (removed.status !== 200 && removed.status !== 204) removedAll = false;
  }
  check("disposable passkey removed", removedAll, enrolledPasskeyIds.join(","));
  await signOut(page);
  await context.close();
}

try {
  const cleanupSql = [
    `delete from auth_magic_link where contact_id in (select id from auth_contact where account_id = (select id from account where public_id='${NONADMIN_ID}') or address='boundary-admin@melodee.localhost')`,
    `delete from auth_session where account_id = (select id from account where public_id='${NONADMIN_ID}')`,
    `delete from auth_session_family where account_id = (select id from account where public_id='${NONADMIN_ID}')`,
    `delete from auth_event where account_id = (select id from account where public_id='${NONADMIN_ID}')`,
    `delete from account_listener_preference where account_id = (select id from account where public_id='${NONADMIN_ID}')`,
    `delete from account_genre_exclusion where account_id = (select id from account where public_id='${NONADMIN_ID}')`,
    `delete from auth_contact where account_id = (select id from account where public_id='${NONADMIN_ID}')`,
    `delete from account where public_id='${NONADMIN_ID}'`,
    `delete from auth_contact where kind='email' and address='boundary-admin@melodee.localhost'`,
  ].join("; ");
  execSync(
    `docker exec ${PG_CONTAINER} psql -U melodee -d melodee -v ON_ERROR_STOP=1 -c "${cleanupSql};"`,
    { stdio: "ignore" },
  );
  check("synthetic non-admin verification account removed", true);
} catch (error) {
  check(
    "synthetic non-admin verification account removed",
    false,
    String(error).slice(0, 200),
  );
}

fs.writeFileSync(
  path.join(DISTRO, "dev/evidence/auth-boundary-report.json"),
  JSON.stringify(report, null, 2),
);
const failed = report.checks.filter((item) => !item.ok);
console.log(
  `\n${report.checks.length - failed.length}/${report.checks.length} checks passed`,
);
if (failed.length) {
  console.log("FAILURES:");
  for (const item of failed) console.log(`- ${item.name}: ${item.detail}`);
}
await browser.close();
process.exit(failed.length ? 1 : 0);
