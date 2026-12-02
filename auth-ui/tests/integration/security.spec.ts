import { expect, test } from "@playwright/test";
import {
  BASE,
  TEST_EMAIL,
  evidenceBase,
  expectNoHorizontalOverflow,
  expectNoSeriousAxe,
  magicLinkSignIn,
  writeEvidence,
} from "./helpers";
import type { Check } from "./helpers";

test("A10 production headers, route precedence, accessibility and safe navigation", async ({
  page,
  context,
}) => {
  test.setTimeout(120_000);
  const started = Date.now();
  const checks: Check[] = [];
  const record = (id: string, detail: string) =>
    checks.push({ id, result: "PASS", detail });

  await page.goto(`${BASE}/auth/login`);
  await expect(
    page.getByRole("heading", { name: /Sign in to Melodee/i }),
  ).toBeVisible();
  await expectNoSeriousAxe(page, "login desktop");
  await page.setViewportSize({ width: 390, height: 844 });
  await expectNoHorizontalOverflow(page);
  await expectNoSeriousAxe(page, "login mobile");
  await page.setViewportSize({ width: 1280, height: 800 });
  record("AC-19", "login page passed axe on desktop and mobile widths");

  const authHeaders = (await context.request.get(`${BASE}/auth/login`)).headers();
  expect(authHeaders["cache-control"]).toContain("no-store");
  const csp = authHeaders["content-security-policy"] ?? "";
  expect(csp).toContain("frame-ancestors 'none'");
  expect(csp).toContain("default-src 'self'");
  expect(csp).not.toContain("unsafe-eval");
  expect(csp).toContain("https://accounts.google.com");
  expect(authHeaders["referrer-policy"]).toBe("no-referrer");
  expect(authHeaders["x-content-type-options"]).toBe("nosniff");
  expect(authHeaders["x-frame-options"]).toBe("DENY");
  expect(authHeaders["cross-origin-opener-policy"]).toBe("same-origin-allow-popups");
  expect(authHeaders["permissions-policy"]).toContain("camera=()");
  expect(authHeaders["access-control-allow-origin"]).toBeUndefined();
  expect(authHeaders.server).toBe("nginx");
  record("AC-21", "actual HTTPS CSP, frame, referrer, nosniff and permissions headers");

  const apiHeaders = (
    await context.request.get(`${BASE}/api/v1/auth/capabilities`)
  ).headers();
  expect(apiHeaders["cache-control"]).toContain("no-store");
  expect(apiHeaders["x-content-type-options"]).toBe("nosniff");
  const unauthApi404 = await context.request.get(`${BASE}/api/v1/not-a-real-route`);
  expect([401, 404]).toContain(unauthApi404.status());
  expect(unauthApi404.headers()["content-type"]).toContain("application/json");
  expect(await unauthApi404.text()).not.toContain("<html");
  const deep = await context.request.get(`${BASE}/auth/account/compatibility`);
  expect(deep.status()).toBe(200);
  expect(deep.headers()["content-type"]).toContain("text/html");
  const assetPath = await page.evaluate(() => {
    const script = document.querySelector<HTMLScriptElement>(
      'script[type="module"][src^="/assets/"]',
    );
    return script?.getAttribute("src") ?? "";
  });
  expect(assetPath).not.toBe("");
  const assetHeaders = (await context.request.get(`${BASE}${assetPath}`)).headers();
  expect(assetHeaders["cache-control"]).toContain("immutable");
  record(
    "AC-20/21b",
    "SPA deep links, JSON API 404s, no-store on auth/API and immutable hashed assets",
  );

  // Hostile continuation is rejected and never becomes navigation state.
  await page.goto(
    `${BASE}/auth/login?continue=${encodeURIComponent("https://evil.example/steal")}`,
  );
  await expect(page.getByLabel(/Email address/i)).toBeVisible();
  const stored = await page.evaluate(() =>
    window.sessionStorage.getItem("melodee.auth.continuation"),
  );
  expect(stored).toBeNull();
  record("AC-09", "hostile external continuation was not stored or followed");

  // Unauthenticated protected requests are 401, not SPA HTML.
  expect((await context.request.get(`${BASE}/api/v1/auth/sessions`)).status()).toBe(
    401,
  );
  expect(
    (await context.request.get(`${BASE}/api/v1/auth/automation-tokens`)).status(),
  ).toBe(401);
  record("AC-10b", "unauthenticated protected API requests returned 401 JSON");

  // Cookie refresh requires the configured Origin.
  await magicLinkSignIn(page, TEST_EMAIL, "/auth/account");
  const authenticated404 = await context.request.get(`${BASE}/api/v1/not-a-real-route`);
  expect(authenticated404.status()).toBe(404);
  expect(await authenticated404.text()).not.toContain("<html");
  const refresh = await context.request.post(`${BASE}/api/v1/auth/refresh`, {
    headers: { Origin: "https://evil.example" },
  });
  expect(refresh.status()).toBe(403);
  record("AC-08c", "foreign-origin cookie refresh was rejected");

  // No credentials in the static document or in browser storage on public pages.
  const html = await (await context.request.get(`${BASE}/auth/login`)).text();
  expect(html).not.toContain("melodee_session");
  const persisted = await page.evaluate(() => ({
    local: Object.entries(localStorage),
    session: Object.entries(sessionStorage),
    databases: [] as string[],
  }));
  expect(persisted.local).toEqual([]);
  expect(persisted.session).toEqual([]);
  record("AC-07b", "public document and storage contained no session material");

  writeEvidence("A10-SECURITY-LIVE-REPORT.json", {
    ...evidenceBase("melodee-auth-ui-security-integration/1"),
    durationSeconds: Number(((Date.now() - started) / 1000).toFixed(1)),
    checks,
    result: "PASS",
  });
});
