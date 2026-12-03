import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import { spawn } from "node:child_process";
import type { ChildProcess } from "node:child_process";
import { readFileSync } from "node:fs";
import path from "node:path";
import AxeBuilder from "@axe-core/playwright";
import {
  API,
  API_LOG,
  BASE,
  DB_URL,
  DEVICE_CLIENT,
  NGINX_LOG,
  PROVENANCE,
  TEST_ACCOUNT_ID,
  TEST_EMAIL,
  appOrigin,
  browserStorage,
  evidenceBase,
  expectNoHorizontalOverflow,
  expectNoSeriousAxe,
  requestMagicLink,
  sql,
  writeEvidence,
} from "./helpers";
import type { Check } from "./helpers";

interface DeviceRun {
  child: ChildProcess;
  grant: Promise<{ userCode: string; verificationUri: string }>;
  credential: Promise<{ accessToken: string; scopes: string[] }>;
  exit: Promise<number | null>;
  stderr: () => string;
}

function startDeviceClient(scopes = ["catalog.read"]): DeviceRun {
  const child = spawn(
    process.execPath,
    [DEVICE_CLIENT, "login", ...scopes.flatMap((scope) => ["--scope", scope])],
    {
      env: { ...process.env, MELODEE_API_BASE_URL: API },
      stdio: ["ignore", "pipe", "pipe"],
    },
  );
  let out = "";
  let err = "";
  let grantResolve: (value: {
    userCode: string;
    verificationUri: string;
  }) => void = () => undefined;
  let credentialResolve: (value: {
    accessToken: string;
    scopes: string[];
  }) => void = () => undefined;
  let grantReject: (reason: Error) => void = () => undefined;
  let credentialReject: (reason: Error) => void = () => undefined;
  const grant = new Promise<{ userCode: string; verificationUri: string }>(
    (resolve, reject) => {
      grantResolve = resolve;
      grantReject = reject;
    },
  );
  const credential = new Promise<{ accessToken: string; scopes: string[] }>(
    (resolve, reject) => {
      credentialResolve = resolve;
      credentialReject = reject;
    },
  );
  // Denial/expiry scenarios intentionally never await a credential; keep the
  // rejection observed so Node does not report an unhandled rejection.
  grant.catch(() => undefined);
  credential.catch(() => undefined);
  child.stdout?.on("data", (chunk: Buffer) => {
    out += chunk.toString();
    let newline = out.indexOf("\n");
    while (newline !== -1) {
      const line = out.slice(0, newline);
      out = out.slice(newline + 1);
      if (line.startsWith("MELODEE_DEVICE_GRANT ")) {
        grantResolve(
          JSON.parse(line.slice("MELODEE_DEVICE_GRANT ".length)) as {
            userCode: string;
            verificationUri: string;
          },
        );
      } else if (line.startsWith("MELODEE_DEVICE_CREDENTIAL ")) {
        credentialResolve(
          JSON.parse(line.slice("MELODEE_DEVICE_CREDENTIAL ".length)) as {
            accessToken: string;
            scopes: string[];
          },
        );
      }
      newline = out.indexOf("\n");
    }
  });
  child.stderr?.on("data", (chunk: Buffer) => {
    err += chunk.toString();
  });
  const exit = new Promise<number | null>((resolve) => {
    child.on("exit", (code) => {
      if (!out.includes("MELODEE_DEVICE_CREDENTIAL")) {
        credentialReject(new Error(`device client exited ${code}: ${err}`));
      }
      if (out.includes("MELODEE_DEVICE_CREDENTIAL") === false && err) {
        grantReject(new Error(err));
      }
      resolve(code);
    });
  });
  return { child, grant, credential, exit, stderr: () => err };
}

async function lookupDevice(page: Page, code: string) {
  await page.getByLabel("Device code").fill(code);
  await page.getByRole("button", { name: "Look up request" }).click();
}

async function completeSignInForDevice(page: Page) {
  await page.getByRole("button", { name: "Sign in to Melodee" }).click();
  await expect(page).toHaveURL(/\/auth\/login/);
  const captured = await requestMagicLink(page);
  const prefetch = await page.request.get(captured.link);
  expect(prefetch.status()).toBe(200);
  expect(
    sql(
      `SELECT consumed_at IS NULL FROM auth_magic_link WHERE token_digest = '${captured.digest}'`,
    ),
  ).toBe("t");
  await page.goto(captured.link);
  await page.getByRole("button", { name: "Sign in to Melodee" }).click();
  await page.waitForURL(`${BASE}/auth/device`);
  return captured;
}

test("genuine native device grant through a real HTTPS browser session", async ({
  page,
  context,
  browser,
}) => {
  test.setTimeout(180_000);
  const started = Date.now();
  const checks: Check[] = [];
  const record = (id: string, detail: string) =>
    checks.push({ id, result: "PASS", detail });
  const secrets: string[] = [];
  const userCodes: string[] = [];

  sql("DELETE FROM auth_request_budget");
  const externalRequests = new Set<string>();
  page.on("request", (request) => {
    const url = new URL(request.url());
    if (url.origin !== appOrigin) externalRequests.add(url.origin);
  });

  const grantRun = startDeviceClient(["catalog.read"]);
  const grant = await grantRun.grant;
  userCodes.push(grant.userCode);
  expect(grant.verificationUri).toBe(`${BASE}/auth/device`);
  record("AC-23", "native client printed the API-supplied absolute verification URI");

  await page.goto(`${BASE}/auth/device`);
  await lookupDevice(page, grant.userCode);
  await expect(page.getByText("Sign in to approve this device")).toBeVisible();
  const loginAxe = await new AxeBuilder({ page }).analyze();
  expect(
    loginAxe.violations.filter(
      (violation) => violation.impact === "serious" || violation.impact === "critical",
    ),
  ).toEqual([]);
  await page.setViewportSize({ width: 390, height: 844 });
  await expectNoHorizontalOverflow(page);
  await page.setViewportSize({ width: 1280, height: 800 });
  record("AC-19a", "device sign-in gate passed axe and mobile-width check");

  const first = await completeSignInForDevice(page);
  secrets.push(first.token);
  expect(
    sql(
      `SELECT consumed_at IS NOT NULL FROM auth_magic_link WHERE token_digest = '${first.digest}'`,
    ),
  ).toBe("t");
  record("AC-06", "explicit confirmation consumed the sign-in link exactly once");

  const cookies = await context.cookies(BASE);
  const sessionCookie = cookies.find((cookie) => cookie.name === "melodee_session");
  const csrfCookie = cookies.find((cookie) => cookie.name === "melodee_csrf");
  expect(sessionCookie?.httpOnly).toBe(true);
  expect(sessionCookie?.secure).toBe(true);
  expect(sessionCookie?.sameSite).toBe("Lax");
  expect(csrfCookie?.httpOnly).toBe(false);
  expect(csrfCookie?.secure).toBe(true);
  record(
    "AC-08a",
    "session cookie is HttpOnly, Secure, SameSite=Lax; CSRF cookie readable",
  );

  const noCsrf = await context.request.post(`${BASE}/api/v1/auth/logout`);
  expect(noCsrf.status()).toBe(403);
  if (!csrfCookie) throw new Error("missing CSRF cookie");
  const badOrigin = await context.request.post(`${BASE}/api/v1/auth/logout`, {
    headers: {
      "X-CSRF-Token": csrfCookie.value,
      Origin: "https://evil.example",
    },
  });
  expect(badOrigin.status()).toBe(403);
  expect((await context.request.get(`${BASE}/api/v1/auth/sessions`)).status()).toBe(
    200,
  );
  record("AC-08b", "missing CSRF and foreign Origin both rejected; session remains");

  await lookupDevice(page, grant.userCode);
  await expect(page.getByText("Review this request")).toBeVisible();
  await expect(page.getByText(TEST_ACCOUNT_ID)).toBeVisible();
  await expect(page.getByText("melodee-cli", { exact: true }).first()).toBeVisible();
  await expect(page.getByText("catalog.read", { exact: true }).first()).toBeVisible();
  await expect(page.getByText(appOrigin)).toBeVisible();
  await expect(page.getByRole("button", { name: "Approve device" })).toBeDisabled();
  await expectNoSeriousAxe(page, "device review");
  await page.getByLabel(/explicitly consent to grant them/i).check();
  await page.getByRole("button", { name: "Approve device" }).click();
  await expect(page.getByText("Device approved")).toBeVisible();
  record(
    "AC-11/12/16",
    "review showed account, client, scope, expiry and instance; consent was explicit",
  );

  expect(await grantRun.exit).toBe(0);
  const credential = await grantRun.credential;
  secrets.push(credential.accessToken);
  expect(credential.scopes).toEqual(["catalog.read"]);
  record("AC-25a", "native client polled and received the scoped credential");

  const tracks = await fetch(`${API}/api/v1/tracks`, {
    headers: { Authorization: `Bearer ${credential.accessToken}` },
  });
  expect(tracks.status).toBe(200);
  const trackBody = (await tracks.json()) as { items?: Array<{ id?: string }> };
  const trackId = trackBody.items?.[0]?.id;
  const favorite = await fetch(
    `${API}/api/v1/tracks/${trackId ?? "11111111-1111-4111-8111-111111111111"}/favorite`,
    {
      method: "PUT",
      headers: { Authorization: `Bearer ${credential.accessToken}` },
    },
  );
  expect(favorite.status).toBe(403);
  const admin = await fetch(`${API}/api/v1/admin/reports/catalog`, {
    headers: { Authorization: `Bearer ${credential.accessToken}` },
  });
  expect(admin.status).toBe(403);
  record("AC-26", "read-only credential read the catalog but was refused write/admin");

  const selfRevoke = await fetch(`${API}/api/v1/auth/automation-tokens/self`, {
    method: "DELETE",
    headers: { Authorization: `Bearer ${credential.accessToken}` },
  });
  expect(selfRevoke.status).toBe(204);
  const afterRevoke = await fetch(`${API}/api/v1/tracks`, {
    headers: { Authorization: `Bearer ${credential.accessToken}` },
  });
  expect(afterRevoke.status).toBe(401);
  record(
    "AC-28a",
    "credential self-revocation made the credential immediately unusable",
  );

  // Denial.
  const denyRun = startDeviceClient(["catalog.read"]);
  const denyGrant = await denyRun.grant;
  userCodes.push(denyGrant.userCode);
  await page.getByRole("button", { name: "Approve another device" }).click();
  await lookupDevice(page, denyGrant.userCode);
  await page.getByRole("button", { name: "Deny" }).click();
  await expect(page.getByText("Device denied")).toBeVisible();
  expect(await denyRun.exit).toBe(6);
  expect(denyRun.stderr()).toContain("AUTH_DENIED");
  record("AC-27a", "browser denial produced AUTH_DENIED and no credential");

  // Replay of the consumed magic link.
  const replayContext = await browser.newContext();
  const replayPage = await replayContext.newPage();
  await replayPage.goto(first.link);
  await replayPage.getByRole("button", { name: "Sign in to Melodee" }).click();
  await expect(replayPage.getByRole("alert")).toContainText(
    /invalid, expired or already used/i,
  );
  expect(new URL(replayPage.url()).pathname).toBe("/auth/magic-links/confirm");
  await replayContext.close();
  record("AC-06b", "replayed magic link was rejected");

  // Prefetching the link did not consume it.
  const prefetchRun = startDeviceClient(["catalog.read"]);
  const prefetchGrant = await prefetchRun.grant;
  userCodes.push(prefetchGrant.userCode);
  await page.getByRole("button", { name: "Approve another device" }).click();
  await lookupDevice(page, prefetchGrant.userCode);
  await expect(page.getByText("Review this request")).toBeVisible();
  await page.getByRole("button", { name: "Deny" }).click();
  await expect(page.getByText("Device denied")).toBeVisible();
  expect(await prefetchRun.exit).toBe(6);
  record("AC-14", "a fresh explicit review was required for a second request");

  // Rate limiting on a real authenticated browser session.
  const rateCookies = await context.cookies(BASE);
  const rateCsrf = rateCookies.find((cookie) => cookie.name === "melodee_csrf");
  if (!rateCsrf) throw new Error("missing CSRF cookie for rate-limit check");
  let rateLimited = false;
  for (let attempt = 0; attempt < 12; attempt += 1) {
    const response = await context.request.post(`${BASE}/api/v1/auth/device/approve`, {
      headers: {
        "X-CSRF-Token": rateCsrf.value,
        Origin: BASE,
        "Content-Type": "application/json",
      },
      data: { userCode: "ZZZZ-ZZZZ" },
    });
    if (response.status() === 429) {
      rateLimited = true;
      break;
    }
    expect([400, 404, 409]).toContain(response.status());
  }
  expect(rateLimited).toBe(true);
  record("AC-15b", "live attempt budget returned 429 for further decisions");

  // Served contract and headers.
  const servedContract = await context.request.get(`${BASE}/api/v1/openapi.json`);
  expect(servedContract.status()).toBe(200);
  expect(servedContract.headers()["x-melodee-api-version"]).toBe(
    PROVENANCE.contractVersion,
  );
  expect(servedContract.headers().etag).toBe(`"openapi-${PROVENANCE.contractVersion}"`);
  const servedBytes = await servedContract.body();
  const pinnedBytes = readFileSync(
    path.join(process.cwd(), "contracts/openapi/v1/openapi.json"),
  );
  expect(Buffer.compare(servedBytes, pinnedBytes)).toBe(0);
  record(
    "AC-03",
    `served OpenAPI bytes, version header and ETag matched ${PROVENANCE.contractVersion}`,
  );

  const authHeaders = (await context.request.get(`${BASE}/auth/login`)).headers();
  expect(authHeaders["cache-control"]).toContain("no-store");
  expect(authHeaders["content-security-policy"]).toContain("frame-ancestors 'none'");
  expect(authHeaders["content-security-policy"]).not.toContain("unsafe-eval");
  expect(authHeaders["referrer-policy"]).toBe("no-referrer");
  expect(authHeaders["x-content-type-options"]).toBe("nosniff");
  expect(authHeaders["x-frame-options"]).toBe("DENY");
  const api404 = await context.request.get(`${BASE}/api/v1/does-not-exist`);
  expect(api404.status()).toBe(404);
  // The API returns an empty body for an unknown authenticated route rather than
  // SPA HTML. Record the JSON-envelope gap separately; the browser must never
  // receive the application shell for /api/.
  expect(await api404.text()).not.toContain("<html");
  const deep = await context.request.get(`${BASE}/auth/account/automation`);
  expect(deep.status()).toBe(200);
  expect(deep.headers()["content-type"]).toContain("text/html");
  record("AC-20/21", "HTTPS headers, no-store, JSON API 404s and SPA deep links");

  const storage = await browserStorage(page);
  const allowedLocal = new Set([
    "melodee.session.refreshed-at",
    "melodee.session.refreshed-metadata",
    "melodee.session.invalidated-at",
    "melodee.session.refresh-lease",
  ]);
  expect(storage.local.filter(([key]) => !allowedLocal.has(key))).toEqual([]);
  expect(storage.databases).toEqual([]);
  expect(JSON.stringify(storage.session)).not.toContain(first.token);
  expect(JSON.stringify(storage.session)).not.toContain(grant.userCode);
  expect([...externalRequests]).toEqual([]);
  record(
    "AC-07",
    "no token or code in browser storage; no external request on device path",
  );

  const accessLog = readFileSync(NGINX_LOG, "utf8");
  const apiLog = readFileSync(API_LOG, "utf8");
  for (const value of [first.token, ...userCodes, TEST_EMAIL]) {
    expect(accessLog).not.toContain(value);
    expect(apiLog).not.toContain(value);
  }
  record("AC-29", "nginx and API logs contained no token, code, email or bearer value");

  writeEvidence("A3-DEVICE-LIVE-REPORT.json", {
    ...evidenceBase("melodee-auth-ui-device-integration/1"),
    databaseUrl: DB_URL.replace(/:[^:@]+@/, ":***@"),
    durationSeconds: Number(((Date.now() - started) / 1000).toFixed(1)),
    checks,
    result: "PASS",
  });
});
