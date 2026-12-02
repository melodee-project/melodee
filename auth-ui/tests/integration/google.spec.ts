import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import {
  BASE,
  GOOGLE_CLIENT_ID,
  GOOGLE_FIXTURE_HTTP,
  GOOGLE_FIXTURE_ISSUER,
  TEST_EMAIL,
  TEST_SECOND_EMAIL,
  evidenceBase,
  magicLinkSignIn,
  writeEvidence,
} from "./helpers";
import type { Check } from "./helpers";

const FAKE_GSI = `
window.google = { accounts: { id: {
  initialize(configuration) { window.__melodeeGsiConfiguration = configuration; },
  async prompt() {
    const configuration = window.__melodeeGsiConfiguration;
    if (!configuration) return;
    try {
      const credential = await window.__melodeeFixtureMint(
        configuration.nonce,
        window.__fixtureSub || "fixture-listener"
      );
      configuration.callback({ credential });
    } catch (error) {
      window.__melodeeGsiError = String(error);
    }
  },
  cancel() { window.__melodeeGsiConfiguration = null; }
} } };
`;

const installedPages = new WeakSet<Page>();

async function installFixtureIdentityProvider(page: Page) {
  if (installedPages.has(page)) return;
  installedPages.add(page);
  await page.exposeFunction(
    "__melodeeFixtureMint",
    async (nonce: string, sub: string) => {
      const response = await fetch(
        `${GOOGLE_FIXTURE_HTTP}/gsi/mint?nonce=${encodeURIComponent(nonce)}&sub=${encodeURIComponent(sub)}`,
      );
      if (!response.ok) throw new Error(`fixture mint returned ${response.status}`);
      const body = (await response.json()) as { credential?: string };
      if (!body.credential) throw new Error("fixture mint returned no credential");
      return body.credential;
    },
  );
  await page.route("https://accounts.google.com/gsi/client", async (route) => {
    await route.fulfill({
      status: 200,
      contentType: "application/javascript",
      body: FAKE_GSI,
    });
  });
}

test("A5 Google identity linking and browser sign-in with a controlled provider", async ({
  page,
  context,
  browser,
}) => {
  test.setTimeout(240_000);
  const started = Date.now();
  const checks: Check[] = [];
  const record = (id: string, detail: string) =>
    checks.push({ id, result: "PASS", detail });
  const secrets: string[] = [];

  expect(GOOGLE_CLIENT_ID).not.toBe("");
  const signInA = await magicLinkSignIn(page, TEST_EMAIL, "/auth/account/identities");
  secrets.push(signInA.token);
  await expect(
    page.getByRole("heading", { name: "Linked identities", exact: true }),
  ).toBeVisible();
  await installFixtureIdentityProvider(page);
  await page.evaluate(() => {
    (window as unknown as { __fixtureSub?: string }).__fixtureSub = "fixture-listener";
  });

  await page.getByRole("button", { name: "Link a Google identity" }).click();
  await expect(page.getByText(/Linked Google identity/i)).toBeVisible({
    timeout: 30_000,
  });
  await expect(page.getByText(GOOGLE_FIXTURE_ISSUER)).toBeVisible();
  const identities = await context.request.get(`${BASE}/api/v1/auth/identities`);
  expect(identities.status()).toBe(200);
  const identityList = (await identities.json()) as Array<{
    provider: string;
    issuer: string;
    subject: string;
  }>;
  expect(identityList).toHaveLength(1);
  expect(identityList[0]?.provider).toBe("google");
  expect(identityList[0]?.issuer).toBe(GOOGLE_FIXTURE_ISSUER);
  record(
    "AC-35a",
    "explicitly linked a Google identity through a server nonce and verified ID token",
  );

  // Existing-account policy: Google sign-in returns to the linked account.
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(page.getByText("You have signed out.")).toBeVisible();
  await page.getByRole("link", { name: "Continue with Google" }).click();
  await page.waitForURL(/google-fixture|localhost:19443/);
  await page.getByRole("button", { name: "Continue" }).click();
  await page.waitForURL(`${BASE}/auth/account?google=signedin`);
  await expect(page.getByText(/You are signed in with Google/i)).toBeVisible();
  await expect(page.getByRole("heading", { name: "Your account" })).toBeVisible();
  const googleCookies = await context.cookies(BASE);
  expect(
    googleCookies.find((cookie) => cookie.name === "melodee_session")?.httpOnly,
  ).toBe(true);
  record(
    "AC-35b",
    "browser Google sign-in used the authorization-code flow and set only a cookie session",
  );

  // A different account links another Google identity, then the first account is
  // refused the same identity. No automatic email linking occurs.
  const secondContext = await browser.newContext();
  const secondPage = await secondContext.newPage();
  const signInB = await magicLinkSignIn(
    secondPage,
    TEST_SECOND_EMAIL,
    "/auth/account/identities",
  );
  secrets.push(signInB.token);
  await installFixtureIdentityProvider(secondPage);
  await secondPage.evaluate(() => {
    (window as unknown as { __fixtureSub?: string }).__fixtureSub = "fixture-other";
  });
  await secondPage.getByRole("button", { name: "Link a Google identity" }).click();
  await expect(secondPage.getByText(/Linked Google identity/i)).toBeVisible({
    timeout: 30_000,
  });

  await page.goto(`${BASE}/auth/account/identities`);
  await installFixtureIdentityProvider(page);
  await page.evaluate(() => {
    (window as unknown as { __fixtureSub?: string }).__fixtureSub = "fixture-other";
  });
  await page.getByRole("button", { name: "Link a Google identity" }).click();
  await expect(
    page.getByText(/already linked to another Melodee account/i),
  ).toBeVisible({
    timeout: 30_000,
  });
  expect(await page.locator("body").innerText()).not.toContain("fixture-other");
  record(
    "AC-36",
    "a provider identity linked to another account was refused; email alone linked nothing",
  );

  // Unlink the second account's identity; the first account's identity is intact.
  await secondPage.getByRole("button", { name: "Unlink" }).click();
  await secondPage.getByRole("button", { name: "Unlink identity" }).click();
  await expect(secondPage.getByText(/Identity unlinked/i)).toBeVisible();
  await secondContext.close();

  // Provider cancellation at the consent page must not create a session. The API
  // currently returns a JSON error on the callback rather than a UI route.
  const cancelContext = await browser.newContext();
  const cancelPage = await cancelContext.newPage();
  await cancelPage.goto(`${BASE}/auth/login`);
  await cancelPage.getByRole("link", { name: "Continue with Google" }).click();
  await cancelPage.waitForURL(/google-fixture|localhost:19443/);
  await cancelPage.getByRole("button", { name: "Cancel" }).click();
  await expect(cancelPage).toHaveURL(/\/api\/v1\/auth\/google\/sign-in\/callback/);
  expect(
    (await cancelContext.cookies(BASE)).find(
      (cookie) => cookie.name === "melodee_session",
    ),
  ).toBeUndefined();
  await cancelContext.close();
  record(
    "AC-35c",
    "provider cancellation created no session; callback error remains a JSON API response (documented UI limitation)",
  );

  // Unlink the first identity.
  await page.getByRole("button", { name: "Unlink" }).click();
  await page.getByRole("button", { name: "Unlink identity" }).click();
  await expect(page.getByText(/Identity unlinked/i)).toBeVisible();
  record("AC-36b", "Google identity was unlinked explicitly");

  writeEvidence("A5-LIVE-REPORT.json", {
    ...evidenceBase("melodee-auth-ui-google-integration/1"),
    provider: "controlled OpenID Connect fixture (not live Google)",
    liveGoogleQualification: "NOT RUN",
    durationSeconds: Number(((Date.now() - started) / 1000).toFixed(1)),
    checks,
    result: "PASS_WITH_LIVE_GOOGLE_NOT_RUN",
  });
});
