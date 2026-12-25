import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";

import { test, expect, type Page } from "@playwright/test";

// The contract version and digest come from the authoritative vendored artifact
// instead of a frozen literal, so this suite verifies agreement with the served
// API rather than pinning one historical release.
const CONTRACT_BYTES = readFileSync(
  new URL("../../contracts/openapi/v1/openapi.json", import.meta.url),
);
const CONTRACT = JSON.parse(CONTRACT_BYTES.toString("utf8")) as {
  info: { version: string };
};
const CONTRACT_SHA256 = createHash("sha256").update(CONTRACT_BYTES).digest("hex");

const ACCOUNT = process.env.INTEGRATION_ACCOUNT_ID ?? "";
const VOLUME_A = process.env.INTEGRATION_VOLUME_A ?? "";
const VOLUME_B = process.env.INTEGRATION_VOLUME_B ?? "";
const ASSET = process.env.INTEGRATION_ASSET ?? "";
const TRACK_A = process.env.INTEGRATION_TRACK_A ?? "";
const TRACK_B = process.env.INTEGRATION_TRACK_B ?? "";
const SECOND_ACCOUNT = process.env.INTEGRATION_SECOND_ACCOUNT ?? "";

async function go(page: Page, path: string) {
  await page.goto(`/admin${path}`, { waitUntil: "domcontentloaded" });
}

test("authenticated shell reads the real API and matches the served contract", async ({
  page,
}) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await go(page, "/");
  await expect(
    page.getByRole("heading", { level: 1, name: "Dashboard Overview" }),
  ).toBeVisible();
  await expect(page.getByText("Session active")).toBeVisible();
  await go(page, "/system/status");
  await expect(
    page.getByRole("heading", { level: 1, name: "System Status" }),
  ).toBeVisible();
  await expect(page.getByText("Admin UI and API contract match")).toBeVisible({
    timeout: 15_000,
  });
  const served = await page.request.get(
    `${process.env.INTEGRATION_API_BASE}/api/v1/openapi.json`,
  );
  expect(served.ok()).toBe(true);
  const servedBytes = await served.body();
  expect(createHash("sha256").update(servedBytes).digest("hex")).toBe(CONTRACT_SHA256);
  const servedContract = JSON.parse(servedBytes.toString("utf8")) as {
    info: { version: string };
  };
  expect(servedContract.info.version).toBe(CONTRACT.info.version);
  await expect(page.getByText(CONTRACT.info.version).first()).toBeVisible();
  expect(errors).toEqual([]);
});

test("seeded catalog reads and selected-row enrichment are real", async ({ page }) => {
  await go(page, "/library/tracks");
  await expect(
    page.getByRole("cell", { name: "Integration Track", exact: true }),
  ).toBeVisible();
  const row = page.getByRole("row", { name: /Integration Track/ });
  await row.getByRole("cell").nth(1).click();
  await expect(page.getByText("Preferred media")).toBeVisible();
  await expect(page.getByText("Jazz", { exact: true })).toBeVisible();
  await page.getByRole("link", { name: "Open", exact: true }).first().click();
  await expect(page).toHaveURL(new RegExp(`/admin/library/tracks/${TRACK_A}`));
  await expect(page.getByText("Jazz", { exact: true }).first()).toBeVisible();

  await go(page, "/library/releases");
  await expect(
    page.getByRole("cell", { name: "Integration Release", exact: true }),
  ).toBeVisible();
  await page.getByRole("link", { name: "Integration Release", exact: true }).click();
  await expect(
    page.getByRole("heading", { level: 1, name: "Integration Release" }),
  ).toBeVisible();
  await expect(
    page.getByText("Integration Track", { exact: true }).first(),
  ).toBeVisible();
});

test("account lifecycle and capability grant/revoke use real server responses", async ({
  page,
}) => {
  await go(page, "/access/accounts");
  await expect(
    page.getByRole("cell", { name: "Integration Catalog Editor", exact: true }),
  ).toBeVisible();
  await page
    .getByRole("link", { name: "Integration Catalog Editor", exact: true })
    .click();
  await expect(
    page.getByRole("heading", { level: 1, name: "Integration Catalog Editor" }),
  ).toBeVisible();

  const reportsRow = page
    .getByRole("row", { name: /Catalog & corrections|Reports/ })
    .filter({ hasText: "admin_reports" });
  await reportsRow.getByRole("button", { name: "Grant" }).click();
  const grantDialog = page.getByRole("dialog", { name: /Grant Reports/ });
  await grantDialog.getByRole("button", { name: "Grant capability" }).click();
  await expect(page.getByText("Capability granted", { exact: true })).toBeVisible();
  await expect(reportsRow.getByRole("button", { name: "Revoke" })).toBeVisible();

  await reportsRow.getByRole("button", { name: "Revoke" }).click();
  const revokeDialog = page.getByRole("dialog", { name: /Revoke Reports/ });
  await revokeDialog.getByLabel(/Type/).fill("REVOKE admin_reports");
  await revokeDialog.getByRole("button", { name: "Revoke capability" }).click();
  await expect(page.getByText("Capability revoked", { exact: true })).toBeVisible();
  await expect(reportsRow.getByRole("button", { name: "Grant" })).toBeVisible();

  await page.getByRole("button", { name: "Disable account" }).click();
  const disableDialog = page.getByRole("dialog", { name: "Disable this account" });
  await disableDialog.getByLabel(/Type/).fill("DISABLE");
  await disableDialog.getByRole("button", { name: "Disable account" }).click();
  await expect(page.getByText("Disabled", { exact: true }).first()).toBeVisible();
  await page.getByRole("button", { name: "Enable account" }).click();
  const enableDialog = page.getByRole("dialog", { name: "Enable this account" });
  await enableDialog.getByRole("button", { name: "Enable account" }).click();
  await expect(page.getByText("Active", { exact: true }).first()).toBeVisible();
  expect(SECOND_ACCOUNT).not.toBe("");
});

test("enqueue and job lifecycle use the durable API queue and SSE", async ({
  page,
}) => {
  await go(page, "/ingest/normalize");
  await expect(page.getByLabel("Storage volume")).toBeVisible();
  await page.getByLabel("Storage volume").click();
  await page.getByRole("option", { name: /integration-primary/ }).click();
  await page.getByLabel("Source path").fill("objects/integration/asset.flac");
  await page.getByLabel("Output path").fill("objects/integration/normalized.mp3");
  await page.getByRole("button", { name: "Queue normalization" }).click();
  await expect(page).toHaveURL(/\/admin\/operations\/jobs\/[0-9a-f-]+/);
  await expect(
    page.getByRole("heading", { level: 1, name: /Normalize job/ }),
  ).toBeVisible();
  await expect(page.getByText("Live progress connected")).toBeVisible({
    timeout: 15_000,
  });
  await expect(
    page.getByText(/Queued|Running|Completed|Failed|Cancelled/).first(),
  ).toBeVisible();
  expect(VOLUME_A).not.toBe("");
});

test("schedule create, run-due and retire are durable", async ({ page }) => {
  await go(page, "/operations/schedules/new");
  await expect(
    page.getByRole("heading", { level: 1, name: "New schedule" }),
  ).toBeVisible();
  await page.getByLabel("Job kind").click();
  await page.getByRole("option", { name: "Cleanup" }).click();
  await page.getByLabel(/Next run/).fill("2026-01-01T00:00");
  await page.getByRole("button", { name: "Create schedule" }).click();
  await expect(page).toHaveURL(/\/admin\/operations\/schedules$/);
  await expect(page.getByText("Cleanup", { exact: true }).first()).toBeVisible();
  await page.getByRole("button", { name: "Run due" }).click();
  await page
    .getByRole("dialog", { name: "Run all due schedules" })
    .getByRole("button", { name: "Run due schedules" })
    .click();
  await expect(
    page.getByText("Run-due request accepted", { exact: true }),
  ).toBeVisible();
  const row = page.getByRole("row", { name: /Cleanup/ }).first();
  await row.getByRole("link", { name: "Retire" }).click();
  const dialog = page.getByRole("dialog", { name: "Retire this schedule" });
  await dialog.getByRole("button", { name: "Retire schedule" }).click();
  await expect(page.getByText("Schedule retired", { exact: true })).toBeVisible();
});

test("storage asset reads and quarantine/release use the real inventory", async ({
  page,
}) => {
  await go(page, `/storage/assets/${ASSET}`);
  await expect(
    page.getByRole("heading", { level: 1, name: /Flac asset/ }),
  ).toBeVisible();
  await expect(
    page.getByText("objects/integration/asset.flac", { exact: true }),
  ).toBeVisible();
  await page.getByRole("link", { name: "Quarantine", exact: true }).click();
  const quarantine = page.getByRole("dialog", { name: "Quarantine this asset" });
  await quarantine.getByRole("button", { name: "Quarantine asset" }).click();
  await expect(page.getByText("Asset quarantined", { exact: true })).toBeVisible();
  await expect(page.getByText("Quarantined", { exact: true }).first()).toBeVisible();
  await page.getByRole("link", { name: "Release quarantine" }).first().click();
  const release = page.getByRole("dialog", { name: "Release quarantine" });
  await release.getByRole("button", { name: "Release quarantine" }).click();
  await expect(page.getByText("Quarantine released", { exact: true })).toBeVisible();
  expect(VOLUME_A).not.toBe(VOLUME_B);
});

test("queue a real cross-volume move job", async ({ page }) => {
  await go(page, `/storage/assets/${ASSET}?action=move`);
  await expect(
    page.getByRole("heading", { level: 1, name: /Flac asset/ }),
  ).toBeVisible();
  const dialog = page.getByRole("dialog", { name: "Queue a cross-volume asset move" });
  await dialog.getByLabel("Target volume").click();
  await page.getByRole("option", { name: /integration-target/ }).click();
  await dialog.getByRole("button", { name: "Queue move job" }).click();
  await expect(page).toHaveURL(/\/admin\/operations\/jobs\/[0-9a-f-]+/);
  await expect(page.getByRole("heading", { level: 1, name: /.*job/ })).toBeVisible();
  const jobId = page.url().split("/").pop();
  await expect
    .poll(
      async () => {
        const response = await page.request.get(`/api/v1/admin/jobs/${jobId}`);
        if (!response.ok()) return `http_${response.status()}`;
        const snapshot = await response.json();
        if (snapshot.state === "failed") {
          const list = await page.request.get("/api/v1/admin/jobs?limit=100");
          const row = (await list.json()).items.find(
            (item: { id: string }) => item.id === jobId,
          );
          return `failed:${row?.failureClass ?? "?"}:${row?.failureSummary ?? "?"}`;
        }
        return snapshot.state;
      },
      { timeout: 30_000, intervals: [500, 1000, 2000] },
    )
    .toBe("succeeded");
  const inventory = await page.request.get(
    `/api/v1/admin/storage/assets?track=${TRACK_A}&limit=10`,
  );
  expect(inventory.ok()).toBe(true);
  const pageBody = await inventory.json();
  const moved = pageBody.items.find((asset: { id: string }) => asset.id === ASSET);
  expect(moved.storageVolumeId).toBe(VOLUME_B);
  expect(moved.relativePath).not.toBe("objects/integration/asset.flac");
});

test("merge and locks record real editorial decisions", async ({ page }) => {
  await go(page, `/corrections/locks/track/${TRACK_A}`);
  await expect(
    page.getByRole("heading", { level: 1, name: "Metadata & asset locks" }),
  ).toBeVisible();
  await page.getByLabel("Supported field").click();
  // "Sort title" is also a supported lock field, so the option name must be exact.
  await page.getByRole("option", { name: "Title", exact: true }).click();
  await page.getByLabel(/Protected value/).fill("Integration Track");
  await page.getByLabel(/Reason/).fill("integration lock verification");
  await page.getByRole("button", { name: "Set lock" }).click();
  await expect(page.getByText("Field lock set", { exact: true })).toBeVisible();
  await expect(page.getByRole("row", { name: /Title/ })).toBeVisible();
  await page.getByRole("button", { name: "Release title lock" }).click();
  await page
    .getByRole("dialog", { name: "Release this field lock" })
    .getByRole("button", { name: "Release lock" })
    .click();
  await expect(page.getByText("Field lock released", { exact: true })).toBeVisible();

  await go(page, `/corrections/merge?source=${TRACK_B}`);
  await expect(
    page.getByRole("heading", { level: 1, name: "Merge canonical Tracks" }),
  ).toBeVisible();
  await page.getByLabel("Target Track id").fill(TRACK_A);
  await page.getByRole("button", { name: "Verify target" }).click();
  await expect(
    page.getByText("Integration Track", { exact: true }).first(),
  ).toBeVisible();
  await page.getByLabel(/Reason/).fill("duplicate confirmed by integration evidence");
  await page.getByLabel(/Type MERGE/).fill("MERGE 33333333");
  await page.getByRole("button", { name: "Merge source into target" }).click();
  await expect(page.getByText("Tracks merged", { exact: true })).toBeVisible();
  await expect(page.getByText("Merge journal", { exact: true })).toBeVisible();
  const splitLink = page.getByRole("link", { name: "Use merge journal to split" });
  const splitHref = await splitLink.getAttribute("href");
  const mergeId =
    new URL(splitHref ?? "", "http://localhost").searchParams.get("mergeId") ?? "";
  expect(mergeId).not.toBe("");
  await splitLink.click();
  await expect(
    page.getByRole("heading", { level: 1, name: "Reverse a Track merge" }),
  ).toBeVisible();
  await page.getByLabel(/Reason/).fill("integration split evidence");
  await page.getByLabel(/Type SPLIT/).fill(`SPLIT ${mergeId.slice(0, 8)}`);
  await page.getByRole("button", { name: "Request split" }).click();
  await expect(
    page.getByText("Split accepted by the server", { exact: true }),
  ).toBeVisible();
});

test("artist alias and scoped match decision are real editorial records", async ({
  page,
}) => {
  await go(page, "/library/artists/11111111-1111-4111-8111-111111111111");
  await expect(
    page.getByRole("heading", { level: 1, name: "Integration Artist" }),
  ).toBeVisible();
  await page.getByRole("tab", { name: "Curation", exact: true }).click();
  await page.locator("#alias-name").fill("Integration Alias");
  await page.locator("#alias-scope").fill("integration");
  await page.getByRole("button", { name: "Create alias" }).click();
  await expect(page.getByText("Artist alias created", { exact: true })).toBeVisible();

  await page.locator("#match-namespace").fill("musicbrainz");
  await page.locator("#match-value").fill("integration-artist-1");
  await page.locator("#match-decision").click();
  await page.getByRole("option", { name: "Accept" }).click();
  await page.locator("#match-reason").fill("integration match evidence");
  await page.getByRole("button", { name: "Record match decision" }).click();
  await expect(
    page.getByText("Match decision recorded", { exact: true }),
  ).toBeVisible();
});

test("release classification is revisioned and review resolution is deliberate", async ({
  page,
}) => {
  await go(page, "/library/releases/44444444-4444-4444-8444-444444444444");
  await expect(
    page.getByRole("heading", { level: 1, name: "Integration Release" }),
  ).toBeVisible();
  await page.getByRole("tab", { name: "Curation", exact: true }).click();
  await page.getByRole("button", { name: "Edit release" }).first().click();
  await page.locator("#release-curation-classification").click();
  await page.getByRole("option", { name: /compilation/i }).click();
  await page.getByRole("button", { name: "Save Release" }).click();
  await expect(page.getByText("Release corrected", { exact: true })).toBeVisible();

  await go(page, "/corrections/reviews");
  await expect(
    page.getByText("Integration ambiguous release", { exact: true }).first(),
  ).toBeVisible();
  await page
    .getByRole("link", { name: "Integration ambiguous release", exact: true })
    .click();
  await expect(
    page.getByRole("heading", { level: 1, name: "Integration ambiguous release" }),
  ).toBeVisible();
  await page.getByLabel("Resolution *").click();
  await page.getByRole("option", { name: "Reject" }).click();
  await page.getByLabel(/Resolution note/).fill("integration review rejection");
  await page.getByRole("button", { name: "Reject review" }).click();
  await expect(
    page.getByText("Review rejected", { exact: true }).first(),
  ).toBeVisible();
  await expect(page.getByText("Rejected", { exact: true }).first()).toBeVisible();
});

test("supplemental session and calibration schemas match the served API", async ({
  page,
}) => {
  await go(page, "/access/devices");
  await expect(
    page.getByRole("heading", { level: 1, name: "Devices & Sessions" }),
  ).toBeVisible();
  await expect(page.getByText("This session", { exact: true }).first()).toBeVisible();
  await expect(page.getByText("No sessions", { exact: true })).toHaveCount(0);

  await go(page, `/library/tracks/${TRACK_A}/quality`);
  await expect(
    page.getByRole("heading", { level: 1, name: /Track Quality/ }),
  ).toBeVisible();
  await expect(page.getByText("synthetic_reference", { exact: true })).toBeVisible();
  await expect(
    page.getByText("Policy revision", { exact: true }).first(),
  ).toBeVisible();
});

test("notification delivery test is queued or explicitly rejected, never assumed delivered", async ({
  page,
}) => {
  await go(page, "/system/notifications");
  await expect(
    page.getByRole("heading", { level: 1, name: "Notification Deliveries" }),
  ).toBeVisible();
  await page.getByRole("button", { name: "Test channel" }).click();
  await page
    .getByRole("dialog", { name: "Send a test notification" })
    .getByRole("button", { name: "Queue test notification" })
    .click();
  await expect(
    page
      .getByText(
        /Test notification queued|Test request returned|The API failed to complete the request/,
      )
      .first(),
  ).toBeVisible();
});

test("automation credential issue and revoke are one-time", async ({ page }) => {
  await go(page, "/integrations/automation/new");
  await page.getByLabel(/^Name/).fill("integration-token");
  await page.getByLabel(/^Purpose/).fill("real-stack acceptance");
  await page.getByRole("button", { name: "Issue credential" }).click();
  await expect(page.getByTestId("one-time-secret")).toBeVisible();
  const tokenText = await page.getByTestId("one-time-secret").innerText();
  expect(tokenText.length).toBeGreaterThan(20);
  await page.getByRole("button", { name: "I have saved it — close" }).click();
  await expect(page.getByText("integration-token", { exact: true })).toBeVisible();
  const row = page.getByRole("row", { name: /integration-token/ });
  await row.getByRole("link", { name: "Revoke" }).click();
  const dialog = page.getByRole("dialog", { name: "Revoke this credential" });
  await dialog.getByLabel(/Type/).fill("REVOKE");
  await dialog.getByRole("button", { name: "Revoke credential" }).click();
  await expect(page.getByText("Credential revoked", { exact: true })).toBeVisible();
});

test("snapshot capture and correction dry-run use server data", async ({ page }) => {
  await go(page, "/reports/snapshots");
  await page.getByLabel("Snapshot kind").click();
  await page.getByRole("option", { name: "Catalog" }).click();
  await page.getByRole("button", { name: "Capture snapshot" }).click();
  await expect(page).toHaveURL(/\/admin\/reports\/snapshots\/[0-9a-f-]+/);
  await expect(
    page.getByRole("heading", { level: 1, name: "Report snapshot" }),
  ).toBeVisible();
  await expect(page.getByText("Snapshot payload (bounded)")).toBeVisible();

  await go(page, "/corrections/transfer");
  await expect(
    page.getByRole("heading", { level: 1, name: "Correction Import / Export" }),
  ).toBeVisible();
  const document = {
    schemaVersion: 1,
    exportedAtMs: Date.now(),
    aliases: [
      {
        artistId: "11111111-1111-4111-8111-111111111111",
        name: "Imported Alias",
        scope: "integration-import",
      },
    ],
    decisions: [],
    fieldLocks: [],
    assetLocks: [],
    merges: [],
  };
  await page.getByLabel("Correction JSON file").setInputFiles({
    name: "corrections.json",
    mimeType: "application/json",
    buffer: Buffer.from(JSON.stringify(document)),
  });
  await expect(page.getByText("Document loaded")).toBeVisible();
  const applyButton = page.getByRole("button", { name: "Apply import" });
  await expect(applyButton).toBeDisabled();
  await page.getByRole("button", { name: "Validate (dry run)" }).click();
  await expect(page.getByText("Dry-run result", { exact: true })).toBeVisible();
  await expect(page.getByText("Document reviewed")).toBeVisible();
  await expect(applyButton).toBeEnabled();
  await applyButton.click();
  const applyDialog = page.getByRole("dialog", {
    name: "Apply this correction document?",
  });
  await applyDialog.getByRole("button", { name: "Apply import" }).click();
  await expect(
    page.getByText("Correction import applied", { exact: true }),
  ).toBeVisible();
  const exported = await page.request.get("/api/v1/admin/corrections/export");
  expect(exported.ok()).toBe(true);
  const persisted = await exported.json();
  expect(
    persisted.aliases.some(
      (alias: { name: string; scope: string }) =>
        alias.name === "Imported Alias" && alias.scope === "integration-import",
    ),
  ).toBe(true);
});

test("revoking a capability is enforced by the server and can be restored", async ({
  page,
}) => {
  await go(page, `/access/accounts/${ACCOUNT}`);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  const storageRow = page.getByRole("row", { name: /admin_storage/ });
  await storageRow.getByRole("button", { name: "Revoke" }).click();
  const dialog = page.getByRole("dialog", { name: /Revoke Storage/ });
  await dialog.getByLabel(/Type/).fill("REVOKE admin_storage");
  await dialog.getByRole("button", { name: "Revoke capability" }).click();
  await expect(page.getByText("Capability revoked", { exact: true })).toBeVisible();
  await go(page, "/storage/volumes");
  await expect(page.getByRole("heading", { name: "Access restricted" })).toBeVisible();
  await go(page, `/access/accounts/${ACCOUNT}`);
  await page
    .getByRole("row", { name: /admin_storage/ })
    .getByRole("button", { name: "Grant" })
    .click();
  await page
    .getByRole("dialog", { name: /Grant Storage/ })
    .getByRole("button", { name: "Grant capability" })
    .click();
  await expect(page.getByText("Capability granted", { exact: true })).toBeVisible();
  await go(page, "/storage/volumes");
  await expect(
    page.getByRole("heading", { level: 1, name: "Storage Locations" }),
  ).toBeVisible();
});

test("anonymous browser is replaced by the dedicated Auth UI", async ({ browser }) => {
  const context = await browser.newContext({
    baseURL: process.env.INTEGRATION_BASE_URL,
    storageState: { cookies: [], origins: [] },
  });
  const page = await context.newPage();
  await page.goto("/admin/library/tracks?tab=quality&utm_source=mail", {
    waitUntil: "domcontentloaded",
  });
  await expect(page).toHaveURL(/\/auth\/login\?continue=/);
  const target = new URL(page.url()).searchParams.get("continue");
  expect(target).toBe("/admin/library/tracks?tab=quality");
  await expect(page.locator("header.shell-header")).toHaveCount(0);
  await expect(page.getByRole("navigation", { name: "Administration" })).toHaveCount(0);
  await context.close();
});

// Destructive: signing out revokes the suite's single bootstrap browser session
// on the server, so every spec that shares that session must already have run.
// `tests/integration/run.sh` runs `@destructive` checks in a final phase.
test(
  "sign-out revokes the server session and closes every same-origin tab",
  { tag: "@destructive" },
  async ({ page, context }) => {
    await go(page, "/");
    await expect(
      page.getByRole("heading", { level: 1, name: "Dashboard Overview" }),
    ).toBeVisible();
    const second = await context.newPage();
    await second.goto("/admin/library/tracks", { waitUntil: "domcontentloaded" });
    await expect(
      second.getByRole("heading", { level: 1, name: "Library · Tracks" }),
    ).toBeVisible();

    await page.getByRole("button", { name: "Account and session menu" }).click();
    await page.getByRole("menuitem", { name: "Sign out" }).click();
    await expect(page).toHaveURL(/\/auth\/login/, { timeout: 15_000 });

    // The other tab receives the shared invalidation and must not keep protected
    // navigation or content.
    await expect(
      second.getByRole("navigation", { name: "Administration" }),
    ).toHaveCount(0, { timeout: 15_000 });

    const denied = await context.request.get(
      `${process.env.INTEGRATION_API_BASE}/api/v1/capabilities`,
    );
    expect([401, 403]).toContain(denied.status());
    await second.close();
  },
);
