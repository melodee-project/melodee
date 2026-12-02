#!/usr/bin/env node
// Real-browser boundary journeys against an already-running disposable stack.
//
// Covers: anonymous account/device routes, shared-context cross-tab logout and
// Back invalidation, first-run recovery readiness, cold Artist/Track/asset/
// merge/artwork detail links, inbound browsing, and the anonymous recipient
// share journey. Evidence only; this does not modify UI source or data beyond
// the synthetic accounts, share and passkey created by the qualification run.

import path from "node:path";
import fs from "node:fs";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const DISTRO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const require = createRequire(path.join(DISTRO, "website/package.json"));
const { chromium } = require("playwright");

const origin = process.env.DEV_ORIGIN;
const mailpit = process.env.DEV_MAILPIT;
const email = process.env.DEV_LOGIN_EMAIL ?? "dev-verify@melodee.localhost";
const evidenceDir = process.env.DEV_EVIDENCE_DIR ?? "";
const spki = process.env.DEV_CERT_SPKI ?? "";
if (!origin || !mailpit) {
  console.error("DEV_ORIGIN and DEV_MAILPIT are required");
  process.exit(2);
}
const checks = [];
const check = (name, ok, detail = "") => checks.push({ name, ok, detail });
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const shot = async (page, name) => {
  if (!evidenceDir) return;
  fs.mkdirSync(evidenceDir, { recursive: true });
  await page.screenshot({
    path: path.join(evidenceDir, `${name}.png`),
    fullPage: true,
  });
};

async function waitForMagicLink(before) {
  for (let attempt = 0; attempt < 120; attempt += 1) {
    await sleep(500);
    const listing = await fetch(`${mailpit}/api/v1/messages?limit=80`).then(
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
        `${mailpit}/api/v1/message/${message.ID}`,
      ).then((r) => r.json());
      const body = `${detail.Text ?? ""}\n${detail.HTML ?? ""}`;
      const absolute = body.match(
        /(https?:\/\/[^"'\s<>]*\/auth\/magic-links\/confirm[^"'\s<>]*)/,
      );
      if (absolute) return absolute[1].replaceAll("&amp;", "&");
      const token = body.match(/token=([A-Za-z0-9_-]{16,})/);
      if (token) return `${origin}/auth/magic-links/confirm?token=${token[1]}`;
    }
  }
  throw new Error("no sign-in mail arrived");
}

async function signIn(page) {
  await page.goto(`${origin}/auth/login`, { waitUntil: "load" });
  await page.getByLabel(/Email address/i).fill(email);
  const before = new Set(
    (
      await fetch(`${mailpit}/api/v1/messages?limit=80`).then((r) => r.json())
    ).messages?.map((message) => message.ID),
  );
  await page.getByRole("button", { name: /send sign-in link/i }).click();
  await page
    .getByText(/If that address can sign in/i)
    .waitFor({ timeout: 15000 });
  const link = await waitForMagicLink(before);
  await page.goto(link, { waitUntil: "domcontentloaded" });
  await page.getByRole("button", { name: "Sign in to Melodee" }).click();
  await page.waitForURL(/\/(admin\/|auth\/account)/, { timeout: 30000 });
}

const browser = await chromium.launch({
  headless: true,
  ...(spki ? { args: [`--ignore-certificate-errors-spki-list=${spki}`] } : {}),
});
try {
  // 0. Login negotiation on a constrained connection: the sign-in page must not
  //    pull the full OpenAPI artifact or an oversized bundle before it is usable.
  {
    const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
    const page = await context.newPage();
    const cdp = await context.newCDPSession(page);
    await cdp.send("Network.enable");
    await cdp.send("Network.emulateNetworkConditions", {
      offline: false,
      latency: 150,
      downloadThroughput: (1.6 * 1024 * 1024) / 8,
      uploadThroughput: (750 * 1024) / 8,
    });
    let transferred = 0;
    const paths = [];
    page.on("response", async (response) => {
      const url = new URL(response.url());
      if (url.origin !== new URL(origin).origin) return;
      paths.push(url.pathname);
      const length = Number(response.headers()["content-length"] ?? 0);
      transferred += Number.isFinite(length) ? length : 0;
    });
    const started = Date.now();
    await page.goto(`${origin}/auth/login`, { waitUntil: "domcontentloaded" });
    await page.getByRole("heading", { name: "Sign in to Melodee" }).waitFor({ timeout: 30000 });
    const elapsed = Date.now() - started;
    check(
      "constrained-network login becomes interactive within budget",
      elapsed < 12000,
      `${elapsed}ms`,
    );
    check(
      "constrained-network login does not fetch the OpenAPI artifact",
      !paths.some((pathname) => pathname.endsWith("/openapi.json")),
      paths.filter((pathname) => pathname.includes("openapi")).join(","),
    );
    check(
      "constrained-network login transfers a bounded entry payload",
      transferred > 0 && transferred < 1_200_000,
      `${transferred} bytes`,
    );
    await context.close();
  }

  // 1. Anonymous account and device routes.
  {
    const context = await browser.newContext({
      viewport: { width: 1280, height: 900 },
    });
    const page = await context.newPage();
    const privateReads = [];
    page.on("request", (request) => {
      const url = new URL(request.url());
      if (
        url.pathname.startsWith("/api/v1/") &&
        !url.pathname.startsWith("/api/v1/auth/")
      ) {
        privateReads.push(url.pathname);
      }
    });
    await page.goto(`${origin}/auth/account`, { waitUntil: "networkidle" });
    await page
      .getByRole("heading", { level: 1 })
      .first()
      .waitFor({ timeout: 15000 });
    const body = await page.locator("body").innerText();
    check(
      "anonymous account route offers sign-in",
      /sign in/i.test(body),
      page.url(),
    );
    check(
      "anonymous account route hides account navigation",
      !/Sign out/i.test(body),
    );
    check(
      "anonymous account route renders no private content",
      !/Sessions|Passkeys|Automation/i.test(body),
    );
    check(
      "anonymous account route makes no private reads",
      privateReads.length === 0,
      privateReads.join(","),
    );
    await shot(page, "anonymous-account");

    await page.goto(`${origin}/auth/device?userCode=ABCD-EFGH`, {
      waitUntil: "networkidle",
    });
    const deviceBody = await page.locator("body").innerText();
    check(
      "anonymous device page explains sign-in",
      /sign in/i.test(deviceBody),
    );
    check(
      "anonymous device page exposes no approval control",
      (await page.getByRole("button", { name: /approve/i }).count()) === 0,
    );
    await context.close();
  }

  // 2. Signed-in journeys: readiness, cold detail links, inbound browsing,
  //    recipient share, then cross-tab logout and Back invalidation.
  const context = await browser.newContext({
    viewport: { width: 1440, height: 900 },
  });
  const page = await context.newPage();
  await signIn(page);

  await page.goto(`${origin}/auth/account`, { waitUntil: "networkidle" });
  const accountBody = await page.locator("body").innerText();
  check(
    "first-run readiness reports sign-in and recovery ready",
    /Sign-in and recovery are ready/i.test(accountBody),
    accountBody.slice(0, 200),
  );
  await shot(page, "account-readiness");

  // Operator diagnostics must stay available when storage readiness fails.
  const library = process.env.DEV_LIBRARY;
  await page.goto(`${origin}/admin/system/status`, { waitUntil: "networkidle" });
  let statusBody = await page.locator("body").innerText();
  check(
    "system status shows database and storage readiness",
    /Database and storage readiness/i.test(statusBody) && /\bready\b/i.test(statusBody),
    statusBody.slice(0, 200),
  );
  if (library) {
    const originalMode = fs.statSync(library).mode & 0o7777;
    try {
      fs.chmodSync(library, 0o000);
      await sleep(1200);
      await page.reload({ waitUntil: "networkidle" });
      statusBody = await page.locator("body").innerText();
      check(
        "storage failure keeps diagnostics available",
        /Storage is not ready/i.test(statusBody),
        statusBody.slice(0, 240),
      );
    } finally {
      fs.chmodSync(library, originalMode);
    }
    await sleep(1200);
    await page.reload({ waitUntil: "networkidle" });
    statusBody = await page.locator("body").innerText();
    check("readiness recovers after storage permissions return", /\bready\b/i.test(statusBody));
  } else {
    check("storage failure diagnostics exercised", false, "DEV_LIBRARY not supplied");
  }

  const ids = await page.evaluate(async () => {
    const get = async (url) => {
      const response = await fetch(url);
      return response.ok ? response.json() : null;
    };
    const [artists, tracks, releases, assets, playlists, volumes] =
      await Promise.all([
        get("/api/v1/artists?limit=1"),
        get("/api/v1/tracks?limit=1"),
        get("/api/v1/releases?limit=1"),
        get("/api/v1/admin/storage/assets?limit=1"),
        get("/api/v1/playlists?limit=1"),
        get("/api/v1/admin/storage/volumes"),
      ]);
    return {
      artist: artists?.items?.[0]?.id ?? null,
      track: tracks?.items?.[0]?.id ?? null,
      release: releases?.items?.[0]?.id ?? null,
      asset: assets?.items?.[0]?.id ?? null,
      playlist: playlists?.items?.[0]?.id ?? null,
      volume: Array.isArray(volumes)
        ? (volumes[0]?.id ?? null)
        : (volumes?.items?.[0]?.id ?? null),
    };
  });

  const coldRoutes = [
    [
      "cold Artist detail",
      ids.artist ? `/admin/library/artists/${ids.artist}` : null,
    ],
    [
      "cold Track detail",
      ids.track ? `/admin/library/tracks/${ids.track}` : null,
    ],
    [
      "cold Release detail",
      ids.release ? `/admin/library/releases/${ids.release}` : null,
    ],
    [
      "cold asset detail",
      ids.asset ? `/admin/storage/assets/${ids.asset}` : null,
    ],
    ["merge history list", "/admin/corrections/merges"],
    ["artwork maintenance", "/admin/library/artwork/maintenance"],
    ["inbound browsing", "/admin/ingest/inbound"],
  ];
  for (const [label, route] of coldRoutes) {
    if (!route) {
      check(label, false, "prerequisite id missing");
      continue;
    }
    await page.goto(`${origin}${route}`, { waitUntil: "networkidle" });
    const heading = await page
      .getByRole("heading", { level: 1 })
      .first()
      .innerText()
      .catch(() => "");
    const text = await page.locator("body").innerText();
    const broken =
      /could not be loaded|not found|unavailable|access denied/i.test(text) &&
      !/No .* found/i.test(text);
    check(
      `${label} renders from a cold link`,
      Boolean(heading) && !broken,
      `${heading} ${broken ? "broken-state" : ""}`,
    );
  }
  if (ids.volume) {
    await page.goto(`${origin}/admin/ingest/inbound`, {
      waitUntil: "networkidle",
    });
    const inboundBody = await page.locator("body").innerText();
    check(
      "inbound browser shows the synthetic fixture directory",
      /fixtures/i.test(inboundBody),
      inboundBody.slice(0, 200),
    );
  }

  // Browser-driven inbound selection and ingestion enqueue (DATA-03). The
  // fixture album was already ingested by dev_verify, so this also exercises the
  // duplicate-safe path while proving the real Admin journey (not a raw API call).
  {
    await page.goto(`${origin}/admin/ingest/new`, { waitUntil: "networkidle" });
    const volumeSelect = page.locator("#ingest-volume");
    await volumeSelect.click();
    const option = page.getByRole("option").filter({ hasText: /Qualification library/i }).first();
    if (await option.count()) {
      await option.click();
      await page.locator("#ingest-source").fill("fixtures");
      await page.getByRole("button", { name: "Queue ingestion" }).click();
      await page.waitForURL(/\/admin\/operations\/jobs\//, { timeout: 30000 });
      const jobBody = await page.locator("body").innerText();
      check(
        "browser can select inbound media and queue ingestion",
        /Ingest job|Job detail|succeeded|running|queued/i.test(jobBody),
        page.url(),
      );
    } else {
      check("browser can select inbound media and queue ingestion", false, "volume option missing");
    }
  }

  // Recipient share: create one through the authenticated session, then open it
  // anonymously in a separate context.
  let shareToken = null;
  let shareFailure = "playlist id missing";
  if (ids.playlist) {
    const result = await page.evaluate(async (playlist) => {
      const csrf = document.cookie
        .split("; ")
        .find((value) => value.startsWith("melodee_csrf="))
        ?.split("=")[1];
      const response = await fetch("/api/v1/shares", {
        method: "POST",
        headers: { "content-type": "application/json", "x-csrf-token": csrf ?? "" },
        body: JSON.stringify({
          targetKind: "playlist",
          targetId: playlist,
          expiresInDays: 1,
        }),
      });
      return { status: response.status, body: await response.text() };
    }, ids.playlist);
    shareFailure = `HTTP ${result.status} ${result.body.slice(0, 160)}`;
    if (result.status === 201) shareToken = JSON.parse(result.body).token ?? null;
  }
  if (shareToken) {
    const anon = await browser.newContext({
      viewport: { width: 1280, height: 900 },
    });
    const anonPage = await anon.newPage();
    const privateCalls = [];
    anonPage.on("request", (request) => {
      const url = new URL(request.url());
      if (
        url.pathname.startsWith("/api/v1/") &&
        !url.pathname.startsWith("/api/v1/public/")
      ) {
        privateCalls.push(url.pathname);
      }
    });
    await anonPage.goto(`${origin}/auth/share/${shareToken}`, {
      waitUntil: "networkidle",
    });
    const shareBody = await anonPage.locator("body").innerText();
    check(
      "anonymous recipient sees the shared Playlist title",
      /Shared list|playlist/i.test(shareBody),
      shareBody.slice(0, 200),
    );
    check(
      "anonymous recipient only calls public share APIs",
      privateCalls.length === 0,
      privateCalls.join(","),
    );
    const play = anonPage.getByRole("button", { name: /^Play / }).first();
    let playbackStatus = null;
    if (await play.count()) {
      const responsePromise = anonPage
        .waitForResponse(
          (response) =>
            response.url().includes("/api/v1/public/shares/") &&
            response.status() === 206,
          { timeout: 15000 },
        )
        .catch(() => null);
      await play.click();
      const playback = await responsePromise;
      playbackStatus = playback?.status() ?? null;
      await anonPage.locator("audio").waitFor({ timeout: 10000 }).catch(() => {});
    }
    check(
      "recipient page exposes playable shared Tracks",
      (await anonPage.locator("audio").count()) > 0,
      `playback=${playbackStatus}`,
    );
    await shot(anonPage, "recipient-share");
    await anon.close();
  } else {
    check(
      "recipient share created",
      false,
      "could not create a share for the playlist",
    );
  }

  // Cross-tab logout + Back/forward invalidation on the real server.
  const other = await context.newPage();
  await page.goto(`${origin}/admin/library/tracks`, {
    waitUntil: "networkidle",
  });
  await other.goto(`${origin}/auth/account`, { waitUntil: "networkidle" });
  // Freeze the protected tab to model a suspended/background tab, log out from
  // the other tab, then resume and require protected content to be gone before
  // it can be shown again.
  const pageCdp = await context.newCDPSession(page);
  await pageCdp.send("Page.setWebLifecycleState", { state: "frozen" }).catch(() => {});
  await other.getByRole("button", { name: "Sign out" }).click();
  await other.waitForURL(/\/auth\/login/, { timeout: 15000 });
  await pageCdp.send("Page.setWebLifecycleState", { state: "active" }).catch(() => {});
  await sleep(300);
  const cleared = await page
    .locator("header.shell-header")
    .waitFor({ state: "detached", timeout: 2000 })
    .then(() => true)
    .catch(() => false);
  check(
    "logout in another tab clears protected content within the budget",
    cleared,
  );
  await page.goBack({ waitUntil: "domcontentloaded" }).catch(() => {});
  await sleep(500);
  check(
    "Back cannot restore the signed-out administration shell",
    (await page.locator("header.shell-header").count()) === 0,
    page.url(),
  );
  await other.close();
  await context.close();
} finally {
  await browser.close();
}

const failed = checks.filter((item) => !item.ok);
if (evidenceDir) {
  fs.mkdirSync(evidenceDir, { recursive: true });
  fs.writeFileSync(
    path.join(evidenceDir, "browser-boundaries.json"),
    `${JSON.stringify({ checks, summary: { total: checks.length, passed: checks.length - failed.length, failed: failed.length } }, null, 1)}\n`,
  );
}
console.log(
  JSON.stringify({
    total: checks.length,
    passed: checks.length - failed.length,
    failed: failed.length,
  }),
);
for (const item of failed) console.log(`FAIL ${item.name} — ${item.detail}`);
process.exitCode = failed.length === 0 ? 0 : 1;
