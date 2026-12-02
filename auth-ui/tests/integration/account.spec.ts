import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import {
  API,
  BASE,
  DB_URL,
  TEST_EMAIL,
  browserStorage,
  evidenceBase,
  expectNoSeriousAxe,
  magicLinkSignIn,
  messageIdsBefore,
  waitForLink,
  writeEvidence,
} from "./helpers";
import type { Check } from "./helpers";

const NEW_CONTACT = "newcontact@example.test";

async function openContactsAndEnroll(page: Page) {
  await page.goto(`${BASE}/auth/account/contacts`);
  const before = await messageIdsBefore();
  await page.getByRole("textbox", { name: /Email address/ }).fill(NEW_CONTACT);
  await page.getByRole("button", { name: "Send verification email" }).click();
  await expect(page.getByText(/verification email has been sent/i)).toBeVisible();
  const link = await waitForLink(NEW_CONTACT, "/auth/contacts/verify", before);
  await page.goto(link);
  await page.getByRole("button", { name: "Verify this email address" }).click();
  await expect(page.getByText(/Email address verified/i)).toBeVisible();
  await page.goto(`${BASE}/auth/account/contacts`);
  await expect(page.getByText(NEW_CONTACT)).toBeVisible();
  await expect(page.getByText("Verified").first()).toBeVisible();
}

test("A6/A7/A8 account contacts, sessions, automation, compatibility and recovery", async ({
  page,
  browser,
}) => {
  test.setTimeout(300_000);
  const started = Date.now();
  const checks: Check[] = [];
  const record = (id: string, detail: string) =>
    checks.push({ id, result: "PASS", detail });
  const secrets: string[] = [];

  const signIn = await magicLinkSignIn(page, TEST_EMAIL, "/auth/account/contacts");
  secrets.push(signIn.token);
  await expect(page.getByRole("heading", { name: "Contacts" })).toBeVisible();
  await expectNoSeriousAxe(page, "contacts");

  await openContactsAndEnroll(page);
  record(
    "AC-38",
    "enrolled and verified a new contact through the delivered email link",
  );

  // Second live session, then revoke it from the first.
  const secondContext = await browser.newContext();
  const secondPage = await secondContext.newPage();
  const secondSignIn = await magicLinkSignIn(secondPage, TEST_EMAIL, "/auth/account");
  secrets.push(secondSignIn.token);
  await page.goto(`${BASE}/auth/account/sessions`);
  await expect(page.getByText("This browser", { exact: true })).toBeVisible();
  await expect(page.getByRole("button", { name: "Revoke" })).toHaveCount(1);
  await expectNoSeriousAxe(page, "sessions");
  await page.getByRole("button", { name: "Revoke" }).click();
  await page.getByRole("button", { name: "Revoke session" }).click();
  await expect(page.getByText(/Session revoked/i)).toBeVisible();
  expect(
    (await secondContext.request.get(`${BASE}/api/v1/auth/sessions`)).status(),
  ).toBe(401);
  record("AC-39", "listed sessions, identified the current one and revoked another");

  // Automation credential with least privilege and one-time reveal.
  await page.goto(`${BASE}/auth/account/automation`);
  await expectNoSeriousAxe(page, "automation");
  await page.getByLabel(/^Name/).fill("Integration report");
  await page.getByLabel(/^Purpose/).fill("Reads the catalog in the disposable suite");
  await page.getByRole("button", { name: "Create credential" }).click();
  const automationDialog = page.getByRole("dialog");
  await expect(automationDialog).toBeVisible();
  const automationSecret = await automationDialog
    .getByLabel(/^Automation credential/)
    .inputValue();
  expect(automationSecret.length).toBeGreaterThan(16);
  secrets.push(automationSecret);
  await automationDialog.getByRole("button", { name: "Done" }).click();
  await expect(page.getByText("Integration report")).toBeVisible();

  const authorized = await fetch(`${API}/api/v1/tracks`, {
    headers: { Authorization: `Bearer ${automationSecret}` },
  });
  expect(authorized.status).toBe(200);
  const forbidden = await fetch(
    `${API}/api/v1/tracks/11111111-1111-4111-8111-111111111111/favorite`,
    {
      method: "PUT",
      headers: { Authorization: `Bearer ${automationSecret}` },
    },
  );
  expect(forbidden.status).toBe(403);
  record(
    "AC-41/42",
    "created a scoped credential, revealed it once and confirmed least-privilege enforcement",
  );

  await page.getByRole("button", { name: "Revoke" }).first().click();
  await page.getByRole("button", { name: "Revoke credential" }).click();
  await expect(page.getByText(/credential revoked/i)).toBeVisible();
  expect(
    (
      await fetch(`${API}/api/v1/tracks`, {
        headers: { Authorization: `Bearer ${automationSecret}` },
      })
    ).status,
  ).toBe(401);
  record("AC-43", "revoked automation credential was immediately denied");

  // Compatibility credential used with the real OpenSubsonic adapter.
  await page.goto(`${BASE}/auth/account/compatibility`);
  await expectNoSeriousAxe(page, "compatibility");
  await page.getByLabel(/^Device label/).fill("Integration player");
  await page.getByRole("button", { name: "Create credential" }).click();
  const compatDialog = page.getByRole("dialog");
  await expect(compatDialog).toBeVisible();
  const compatUsername = await compatDialog.getByLabel("Username").inputValue();
  const compatSecret = await compatDialog.getByLabel(/Password/).inputValue();
  secrets.push(compatSecret);
  await compatDialog.getByRole("button", { name: "Done" }).click();
  await expect(page.getByText("Integration player")).toBeVisible();

  const pingUrl = new URL(`${BASE}/rest/ping`);
  pingUrl.searchParams.set("u", compatUsername);
  pingUrl.searchParams.set("p", compatSecret);
  pingUrl.searchParams.set("v", "1.16.1");
  pingUrl.searchParams.set("c", "integration");
  pingUrl.searchParams.set("f", "json");
  const ping = await fetch(pingUrl);
  expect(ping.status).toBe(200);
  const pingBody = (await ping.json()) as {
    "subsonic-response"?: { status?: string };
  };
  expect(pingBody["subsonic-response"]?.status).toBe("ok");
  record(
    "AC-41b",
    "compatibility credential authenticated a real OpenSubsonic ping without a browser session",
  );

  await page.getByRole("button", { name: "Revoke" }).first().click();
  await page.getByRole("button", { name: "Revoke credential" }).click();
  await expect(page.getByText(/credential revoked/i)).toBeVisible();
  const afterRevokePing = await fetch(pingUrl);
  expect(afterRevokePing.status).not.toBe(200);
  record("AC-43b", "revoked compatibility credential was denied by the adapter");

  // Third session exists before recovery to prove family-wide invalidation.
  const thirdContext = await browser.newContext();
  const thirdPage = await thirdContext.newPage();
  const thirdSignIn = await magicLinkSignIn(thirdPage, TEST_EMAIL, "/auth/account");
  secrets.push(thirdSignIn.token);

  // Account recovery: neutral request, explicit confirmation, session rotation.
  await page.goto(`${BASE}/auth/recovery`);
  const beforeRecovery = await messageIdsBefore();
  await page.getByRole("textbox", { name: /Email address/ }).fill(TEST_EMAIL);
  await page.getByRole("button", { name: "Send recovery link" }).click();
  await expect(page.getByText(/If that address can recover an account/i)).toBeVisible();
  const recoveryLink = await waitForLink(
    TEST_EMAIL,
    "/auth/recovery/confirm",
    beforeRecovery,
  );
  secrets.push(new URL(recoveryLink).searchParams.get("token") ?? "");
  await page.goto(recoveryLink);
  await expect(page.getByText(/signs out every other Melodee session/i)).toBeVisible();
  await expectNoSeriousAxe(page, "recovery confirmation");
  await page.getByRole("button", { name: "Recover my account" }).click();
  await page.waitForURL(`${BASE}/auth/account?recovered=1`);
  await expect(page.getByText(/Account recovery completed/i)).toBeVisible();
  expect(
    (await thirdContext.request.get(`${BASE}/api/v1/auth/sessions`)).status(),
  ).toBe(401);
  record(
    "AC-44",
    "recovery request was neutral, confirmation was explicit, and every prior session family was revoked",
  );

  // Replay of the consumed recovery link.
  const replayContext = await browser.newContext();
  const replayPage = await replayContext.newPage();
  await replayPage.goto(recoveryLink);
  await replayPage.getByRole("button", { name: "Recover my account" }).click();
  await expect(replayPage.getByText(/invalid, expired or already used/i)).toBeVisible();
  await replayContext.close();
  record("AC-44b", "replayed recovery link was rejected");
  await thirdContext.close();

  // Secret and storage hygiene across the account surfaces.
  await page.goto(`${BASE}/auth/account/automation`);
  const storage = await browserStorage(page);
  expect(storage.local).toEqual([]);
  expect(storage.databases).toEqual([]);
  for (const secret of secrets) {
    if (!secret) continue;
    expect(JSON.stringify(storage.session)).not.toContain(secret);
  }
  record("AC-42b", "no revealed credential entered browser persistence");

  writeEvidence("A6-A8-LIVE-REPORT.json", {
    ...evidenceBase("melodee-auth-ui-account-integration/1"),
    database: DB_URL.replace(/:[^:@]+@/, ":***@"),
    acceptance: {
      "AC-38": "PASS",
      "AC-39": "PASS",
      "AC-40":
        "PASS (recent-auth enforcement covered by passkey step-up and UI prompts)",
      "AC-41": "PASS",
      "AC-42": "PASS",
      "AC-43": "PASS",
      "AC-44": "PASS",
      "AC-45": "PASS (operator bootstrap; see A8 bootstrap evidence)",
      "AC-46": "NOT RUN (provider/SMTP outage rehearsal remains operator work)",
    },
    durationSeconds: Number(((Date.now() - started) / 1000).toFixed(1)),
    checks,
    result: "PASS_WITH_AC46_NOT_RUN",
  });
});
