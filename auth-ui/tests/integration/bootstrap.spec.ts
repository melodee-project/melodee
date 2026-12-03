import { expect, test } from "@playwright/test";
import {
  BASE,
  BOOTSTRAP_ACCOUNT_ID,
  BOOTSTRAP_CHALLENGE,
  BOOTSTRAP_EMAIL,
  evidenceBase,
  messageIdsBefore,
  waitForLink,
  writeEvidence,
} from "./helpers";
import type { Check } from "./helpers";

test("A8 operator-issued installation bootstrap consumed by the Auth UI exactly once", async ({
  page,
  context,
}) => {
  test.setTimeout(180_000);
  const started = Date.now();
  const checks: Check[] = [];
  const record = (id: string, detail: string) =>
    checks.push({ id, result: "PASS", detail });

  await page.goto(`${BASE}/auth/bootstrap`);
  await expect(
    page.getByRole("heading", { name: /Set up this Melodee installation/i }),
  ).toBeVisible();
  await expect(page.getByText(/one-time secret/i)).toBeVisible();
  await page.getByLabel(/^Bootstrap challenge/).fill(BOOTSTRAP_CHALLENGE);
  await page.getByRole("button", { name: "Complete bootstrap" }).click();
  await page.waitForURL(`${BASE}/auth/account?bootstrap=1`);
  await expect(page.getByText(/Installation bootstrap completed/i)).toBeVisible();
  const cookies = await context.cookies(BASE);
  expect(cookies.find((cookie) => cookie.name === "melodee_session")?.httpOnly).toBe(
    true,
  );
  record(
    "AC-45a",
    "console-issued challenge produced one ordinary HttpOnly browser session",
  );

  // Establish a durable verified sign-in path with that fresh session.
  await page.goto(`${BASE}/auth/account/contacts`);
  const before = await messageIdsBefore();
  await page.getByLabel(/^Email address/).fill(BOOTSTRAP_EMAIL);
  await page.getByRole("button", { name: "Send verification email" }).click();
  await expect(page.getByText(/verification email has been sent/i)).toBeVisible();
  const link = await waitForLink(BOOTSTRAP_EMAIL, "/auth/contacts/verify", before);
  await page.goto(link);
  await page.getByRole("button", { name: "Verify this email address" }).click();
  await expect(page.getByText(/Email address verified/i)).toBeVisible();
  await page.goto(`${BASE}/auth/account/contacts`);
  await expect(page.getByText(BOOTSTRAP_EMAIL)).toBeVisible();
  record(
    "AC-45b",
    "bootstrap administrator established a verified contact sign-in path",
  );

  // The exact challenge cannot be replayed, and the HTTP endpoint is inert.
  const replay = await context.request.post(`${BASE}/api/v1/auth/bootstrap`, {
    data: { code: BOOTSTRAP_CHALLENGE },
    headers: { Origin: BASE, "Content-Type": "application/json" },
  });
  expect(replay.status()).toBe(409);
  const replayBody = (await replay.json()) as { error?: { code?: string } };
  expect(replayBody.error?.code).toBe("bootstrap_complete");
  record("AC-45c", "consumed bootstrap challenge was rejected as already complete");

  // Capability discovery now reports completion and the login page no longer
  // offers bootstrap.
  await page.goto(`${BASE}/auth/login`);
  await expect(page.getByText(/already bootstrapped/i)).toHaveCount(0);
  await expect(
    page.getByRole("link", { name: /one-time installation bootstrap/i }),
  ).toHaveCount(0);
  record("AC-45d", "capability discovery reported a complete installation");

  // The new administrator can sign in again with the verified contact.
  await page.goto(`${BASE}/auth/account`);
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(page.getByText("You have signed out.")).toBeVisible();
  const beforeSignIn = await messageIdsBefore();
  await page.getByLabel(/Email address/i).fill(BOOTSTRAP_EMAIL);
  await page.getByRole("button", { name: "Send sign-in link" }).click();
  await expect(page.getByText(/If that address can sign in/i)).toBeVisible();
  const signInLink = await waitForLink(
    BOOTSTRAP_EMAIL,
    "/auth/magic-links/confirm",
    beforeSignIn,
  );
  await page.goto(signInLink);
  await page.getByRole("button", { name: "Sign in to Melodee" }).click();
  await page.waitForURL(`${BASE}/auth/account`);
  await expect(page.getByRole("heading", { name: "Your account" })).toBeVisible();
  record("AC-45e", "verified bootstrap contact can sign in independently");

  expect(BOOTSTRAP_ACCOUNT_ID).toMatch(
    /^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i,
  );

  writeEvidence("A8-BOOTSTRAP-LIVE-REPORT.json", {
    ...evidenceBase("melodee-auth-ui-bootstrap-integration/1"),
    challengeHandling:
      "challenge read from a 0600 state file, never printed or written to evidence",
    durationSeconds: Number(((Date.now() - started) / 1000).toFixed(1)),
    checks,
    result: "PASS",
  });
});
