import { expect } from "@playwright/test";
import type { BrowserContext, Page } from "@playwright/test";
import AxeBuilder from "@axe-core/playwright";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import path from "node:path";

export function required(name: string): string {
  const value = process.env[name];
  if (!value) throw new Error(`integration environment is missing ${name}`);
  return value;
}

export const BASE = required("AUTH_UI_BASE_URL");
export const API = required("MELODEE_API_BASE_URL");
export const MAILPIT = required("MAILPIT_URL");
export const DB_URL = required("MELODEE_DATABASE_URL");
export const TEST_EMAIL = required("TEST_EMAIL");
export const TEST_ACCOUNT_ID = required("TEST_ACCOUNT_ID");
export const TEST_SECOND_EMAIL = required("TEST_SECOND_EMAIL");
export const TEST_SECOND_ACCOUNT_ID = required("TEST_SECOND_ACCOUNT_ID");
export const BOOTSTRAP_EMAIL = required("BOOTSTRAP_EMAIL");
export const BOOTSTRAP_ACCOUNT_ID = required("BOOTSTRAP_ACCOUNT_ID");
export const BOOTSTRAP_CHALLENGE = required("BOOTSTRAP_CHALLENGE");
export const GOOGLE_FIXTURE_HTTP = required("GOOGLE_FIXTURE_HTTP");
export const GOOGLE_CLIENT_ID = required("GOOGLE_CLIENT_ID");
export const GOOGLE_FIXTURE_ISSUER = required("GOOGLE_FIXTURE_ISSUER");
export const DEVICE_CLIENT = required("MELODEE_DEVICE_CLIENT");
export const NGINX_LOG = required("NGINX_LOG");
export const API_LOG = required("API_LOG");
export const EVIDENCE_DIR = required("EVIDENCE_DIR");
export const PROVENANCE = JSON.parse(
  readFileSync(path.join(process.cwd(), "contracts/openapi/PROVENANCE.json"), "utf8"),
) as { contractVersion: string; artifactSha256: string };

export const appOrigin = new URL(BASE).origin;

export function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

export function sql(query: string): string {
  return execFileSync("psql", [DB_URL, "-v", "ON_ERROR_STOP=1", "-tAc", query], {
    encoding: "utf8",
  }).trim();
}

interface MailpitSummary {
  ID: string;
  To?: Array<{ Address: string }>;
}

interface MailpitMessage {
  Text?: string;
}

export async function mailpitMessages(): Promise<MailpitSummary[]> {
  const response = await fetch(`${MAILPIT}/api/v1/messages`);
  if (!response.ok) throw new Error(`mailpit list returned ${response.status}`);
  const body = (await response.json()) as { messages?: MailpitSummary[] };
  return body.messages ?? [];
}

export async function messageIdsBefore(): Promise<Set<string>> {
  return new Set((await mailpitMessages()).map((message) => message.ID));
}

export async function waitForLink(
  email: string,
  pathname: string,
  before: Set<string>,
  timeoutMs = 20_000,
): Promise<string> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    for (const summary of await mailpitMessages()) {
      if (before.has(summary.ID)) continue;
      const to = summary.To?.some(
        (recipient) => recipient.Address.toLowerCase() === email.toLowerCase(),
      );
      if (!to) continue;
      const response = await fetch(`${MAILPIT}/api/v1/message/${summary.ID}`);
      if (!response.ok) continue;
      const message = (await response.json()) as MailpitMessage;
      const pattern = new RegExp(
        `https://[^\\s]+${pathname.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\?token=[A-Za-z0-9._~-]+`,
      );
      const match = pattern.exec(message.Text ?? "");
      if (match?.[0]) return match[0];
    }
    await sleep(250);
  }
  throw new Error(`captured SMTP message did not contain ${pathname}`);
}

export interface CapturedLink {
  link: string;
  token: string;
  digest: string;
}

export async function requestMagicLink(
  page: Page,
  email = TEST_EMAIL,
): Promise<CapturedLink> {
  // Each scenario starts with a deterministic request budget in this disposable
  // installation. Magic-link rate-limit mapping is covered by unit tests; the
  // live device-approval budget test below intentionally does not clear it.
  sql("DELETE FROM auth_request_budget");
  const before = await messageIdsBefore();
  await page.getByLabel(/Email address/i).fill(email);
  await page.getByRole("button", { name: "Send sign-in link" }).click();
  await expect(page.getByText(/If that address can sign in/i)).toBeVisible();
  const link = await waitForLink(email, "/auth/magic-links/confirm", before);
  const parsed = new URL(link);
  expect(parsed.origin).toBe(appOrigin);
  expect(parsed.pathname).toBe("/auth/magic-links/confirm");
  const token = parsed.searchParams.get("token");
  if (!token) throw new Error("sign-in link has no token");
  return {
    link,
    token,
    digest: createHash("sha256").update(token).digest("hex"),
  };
}

export async function magicLinkSignIn(
  page: Page,
  email: string,
  continuation = "/auth/account",
): Promise<CapturedLink> {
  await page.goto(`${BASE}/auth/login?continue=${encodeURIComponent(continuation)}`);
  const captured = await requestMagicLink(page, email);
  await page.goto(captured.link);
  await expect(page.getByRole("button", { name: "Sign in to Melodee" })).toBeVisible();
  await page.getByRole("button", { name: "Sign in to Melodee" }).click();
  await page.waitForURL(`${BASE}${continuation}`);
  return captured;
}

export async function csrfToken(context: BrowserContext): Promise<string> {
  const cookie = (await context.cookies(BASE)).find(
    (candidate) => candidate.name === "melodee_csrf",
  );
  if (!cookie) throw new Error("missing CSRF cookie");
  return cookie.value;
}

export interface VirtualAuthenticator {
  cdp: Awaited<ReturnType<BrowserContext["newCDPSession"]>>;
  authenticatorId: string;
}

export async function addVirtualAuthenticator(
  context: BrowserContext,
  page: Page,
): Promise<VirtualAuthenticator> {
  const cdp = await context.newCDPSession(page);
  await cdp.send("WebAuthn.enable");
  const result = (await cdp.send("WebAuthn.addVirtualAuthenticator", {
    options: {
      protocol: "ctap2",
      transport: "internal",
      hasResidentKey: true,
      hasUserVerification: true,
      isUserVerified: true,
      automaticPresenceSimulation: true,
    },
  })) as { authenticatorId?: string };
  if (!result.authenticatorId) throw new Error("virtual authenticator was not created");
  return { cdp, authenticatorId: result.authenticatorId };
}

export async function setPresence(
  authenticator: VirtualAuthenticator,
  enabled: boolean,
): Promise<void> {
  await authenticator.cdp.send("WebAuthn.setAutomaticPresenceSimulation", {
    authenticatorId: authenticator.authenticatorId,
    enabled,
  });
}

export async function expectNoSeriousAxe(page: Page, label: string): Promise<void> {
  const results = await new AxeBuilder({ page }).analyze();
  const serious = results.violations.filter(
    (violation) => violation.impact === "serious" || violation.impact === "critical",
  );
  expect(
    serious.map(
      (violation) =>
        `${violation.id}: ${violation.help} [${violation.nodes
          .map((node) => node.target.join(" "))
          .join(", ")}]`,
    ),
    `${label} accessibility`,
  ).toEqual([]);
}

export async function expectNoHorizontalOverflow(page: Page): Promise<void> {
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= window.innerWidth + 1,
    ),
  ).toBe(true);
}

export async function browserStorage(page: Page): Promise<{
  local: Array<[string, string]>;
  session: Array<[string, string]>;
  databases: string[];
}> {
  return (await page.evaluate(async () => {
    const databases =
      typeof indexedDB.databases === "function" ? await indexedDB.databases() : [];
    return {
      local: Object.entries(localStorage),
      session: Object.entries(sessionStorage),
      databases: databases.map((database) => database.name ?? "unknown"),
    };
  })) as {
    local: Array<[string, string]>;
    session: Array<[string, string]>;
    databases: string[];
  };
}

export interface Check {
  id: string;
  result: "PASS" | "FAIL" | "BLOCKED" | "NOT RUN";
  detail: string;
}

export function writeEvidence(filename: string, data: Record<string, unknown>): void {
  writeFileSync(
    path.join(EVIDENCE_DIR, filename),
    `${JSON.stringify(data, null, 2)}\n`,
  );
}

export function evidenceBase(schema: string): Record<string, unknown> {
  return {
    schema,
    generatedAt: new Date().toISOString(),
    fixture: `disposable PostgreSQL 17.6, Mailpit, real API ${PROVENANCE.contractVersion}, real nginx HTTPS front door, Chromium 159`,
    apiContract: process.env.API_CONTRACT_VERSION ?? PROVENANCE.contractVersion,
    artifactSha256: PROVENANCE.artifactSha256,
    upstreamApiCommit: process.env.UPSTREAM_API_COMMIT ?? "unknown",
    deviceClient: "tests/integration/device-client.mjs (deterministic native client)",
    upstreamCli: {
      commit: process.env.UPSTREAM_CLI_COMMIT ?? "unknown",
      status: `CLI vendors contract ${PROVENANCE.contractVersion}; joint CLI device-authorization verification remains separate work`,
    },
    node: process.version,
    playwright: process.env.PLAYWRIGHT_VERSION ?? "unknown",
    hardwareAuthenticator: "NOT RUN (Chromium virtual authenticator only)",
    liveGoogle: "NOT RUN (controlled OpenID Connect fixture only)",
  };
}

/** Assert a secret never appears in browser persistence, nginx or API logs. */
export async function expectNoSecretLeak(page: Page, secrets: string[]): Promise<void> {
  const storage = await browserStorage(page);
  // The shared session protocol deliberately persists only non-secret
  // coordination values (lock/refresh timestamps); no token may live there.
  const allowed = new Set([
    "melodee.session.refreshed-at",
    "melodee.session.refreshed-metadata",
    "melodee.session.invalidated-at",
    "melodee.session.refresh-lease",
  ]);
  expect(
    storage.local.filter(([key]) => !allowed.has(key)),
    "unexpected localStorage entries",
  ).toEqual([]);
  expect(storage.databases, "IndexedDB must be unused").toEqual([]);
  const serialized = JSON.stringify(storage.session);
  const accessLog = readFileSync(NGINX_LOG, "utf8");
  const apiLog = readFileSync(API_LOG, "utf8");
  for (const secret of secrets) {
    if (!secret) continue;
    expect(serialized.includes(secret), "secret in browser storage").toBe(false);
    expect(accessLog.includes(secret), "secret in nginx log").toBe(false);
    expect(apiLog.includes(secret), "secret in API log").toBe(false);
  }
  expect(accessLog).not.toContain("token=");
  expect(accessLog).not.toContain("userCode=");
  expect(apiLog).not.toContain("Bearer ");
}
