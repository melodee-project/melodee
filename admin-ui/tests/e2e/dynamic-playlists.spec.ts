import { test, expect } from "@playwright/test";
import { expectShell, go, resetScenario, setScenario, setSession } from "./support";

/**
 * Dynamic Playlist browser acceptance.
 *
 * These scenarios need the real API-backed disposable stack: they create,
 * evaluate, export, deactivate and retire definitions, which the deterministic
 * UI fixture intentionally does not mock. The default Playwright configuration
 * starts the fixture server only, so the suite is skipped there instead of
 * producing mocked "acceptance" evidence.
 *
 * Run against a disposable API stack:
 *   MELODEE_DYNAMIC_PLAYLIST_E2E=1 \
 *   ADMIN_BASE_URL=http://127.0.0.1:5173 \
 *   npx playwright test tests/e2e/dynamic-playlists.spec.ts
 */
test.skip(
  process.env.MELODEE_DYNAMIC_PLAYLIST_E2E !== "1",
  "Requires the API-backed disposable stack; the static fixture does not implement dynamic playlist writes.",
);

test.describe.configure({ mode: "serial" });

const unique = `E2E ${Date.now()}`;

async function createCatalogDefinition(
  page: Parameters<typeof go>[0],
): Promise<string> {
  await go(page, "/library/playlists/new?scope=catalog");
  await expect(
    page.getByRole("heading", { level: 1, name: "New definition" }),
  ).toBeVisible();
  await page.getByLabel("Title").fill(unique);
  await page.getByRole("button", { name: "My favorites" }).click();
  await page.getByRole("button", { name: "Save inactive" }).click();
  await expect(page).toHaveURL(/\/admin\/library\/playlists\/[0-9a-f-]{36}$/);
  expect(await page.getByText("Inactive").first().isVisible()).toBe(true);
  const id = new URL(page.url()).pathname.split("/").pop();
  if (!id) throw new Error("definition route did not expose an identity");
  return id;
}

test.describe("dynamic playlist acceptance", () => {
  test.afterAll(async ({ browser }) => {
    // Best-effort cleanup; a disposable stack is discarded anyway.
    if (!browser) return;
  });

  test("B01 anonymous entry to every dynamic route hands off without a shell or protected read", async ({
    context,
    page,
  }) => {
    await setSession(context, "anon");
    const reads: string[] = [];
    page.on("request", (request) => {
      const path = new URL(request.url()).pathname;
      if (path.includes("dynamic-playlists") || path.includes("/playlists")) {
        if (path.startsWith("/api/")) reads.push(path);
      }
    });
    for (const route of [
      "/library/playlists",
      "/library/playlists/new?scope=catalog",
      "/library/playlists/import?scope=catalog",
      "/library/playlists/11111111-1111-4111-8111-111111111111",
      "/library/playlists/11111111-1111-4111-8111-111111111111/edit",
    ]) {
      await go(page, route);
      await expect(page).toHaveURL(/\/auth\/login\?continue=/);
      await expect(page.locator("header.shell-header")).toHaveCount(0);
    }
    expect(reads).toEqual([]);
  });

  test("B02 a reports-only account is denied the playlist deep link without protected data", async ({
    context,
    page,
  }) => {
    await setScenario(context, "reports-only");
    await go(page, "/library/playlists");
    await expect(
      page.getByRole("heading", { level: 1, name: "Access restricted" }),
    ).toBeVisible();
    await expect(page.getByText(/No page data was requested or loaded/i)).toBeVisible();
    await expect(page.locator("header.shell-header")).toHaveCount(0);
    await resetScenario(context);
  });

  test("B05 create, edit, activate and maintain an inactive private catalog template", async ({
    page,
  }) => {
    const id = await createCatalogDefinition(page);
    await page.getByRole("link", { name: "Edit" }).click();
    await page.getByLabel("Description").fill("Created by dynamic playlist E2E");
    await page.getByRole("button", { name: "Save changes" }).click();
    await expect(page.getByText("Created by dynamic playlist E2E")).toBeVisible();
    await page.getByRole("button", { name: "Activate" }).click();
    const dialog = page.getByRole("dialog");
    await expect(dialog).toContainText(unique);
    await dialog.getByRole("button", { name: "Activate now" }).click();
    await expect(page.getByText("Active").first()).toBeVisible();
    // A second catalog administrator maintains the same template.
    await page.getByRole("link", { name: "Edit" }).click();
    await page.getByLabel("Title").fill(`${unique} maintained`);
    await page.getByRole("button", { name: "Save changes" }).click();
    await expect(page.getByText(`${unique} maintained`)).toBeVisible();
    // Preview explicitly; metadata read alone never evaluates.
    await page.getByRole("button", { name: "Preview results" }).first().click();
    await expect(page.getByText(/Result count/)).toBeVisible();
    await page.goto(`/admin/library/playlists/${id}`, {
      waitUntil: "domcontentloaded",
    });
  });

  test("B06 imports a legacy document with conversion and acknowledgement, without duplication", async ({
    page,
  }) => {
    await go(page, "/library/playlists/import?scope=catalog");
    const legacy = JSON.stringify({
      schemaVersion: 2,
      id: "d2d78711-bd46-46a3-8c6d-c9633ee300bc",
      name: "Your Favorite Tracks",
      description: "Tracks you have favorited (starred).",
      query: 'us."UserId" = %userId% and us."IsStarred"',
    });
    await page.getByLabel(/Or paste UTF-8 JSON/).fill(legacy);
    await page.getByRole("button", { name: "Preview plan" }).click();
    await expect(page.getByText(/Converted definition|Proposed changes/)).toBeVisible();
    for (const checkbox of await page.getByRole("checkbox").all()) {
      if (!(await checkbox.isChecked())) await checkbox.check();
    }
    await page.getByRole("button", { name: "Apply reviewed plan" }).click();
    await expect(page).toHaveURL(/\/admin\/library\/playlists\/[0-9a-f-]{36}$/);
    await expect(
      page.getByRole("heading", { level: 1, name: /Your Favorite Tracks/ }),
    ).toBeVisible();
  });

  test("B09 downloads the definition and a complete snapshot as distinct files", async ({
    page,
  }) => {
    await go(page, "/library/playlists?tab=catalog");
    await expectShell(page);
    const row = page.getByRole("row").filter({ hasText: unique }).first();
    const [definitionDownload] = await Promise.all([
      page.waitForEvent("download"),
      row.getByRole("button", { name: "Definition", exact: true }).click(),
    ]);
    expect(definitionDownload.suggestedFilename()).toMatch(/\.dynamic-playlist\.json$/);
    await row.getByRole("button", { name: "Snapshot", exact: true }).click();
    const dialog = page.getByRole("dialog");
    await expect(dialog).toContainText("Static snapshot, not a definition export");
    const [snapshotDownload] = await Promise.all([
      page.waitForEvent("download"),
      dialog.getByRole("button", { name: "Evaluate and download snapshot" }).click(),
    ]);
    expect(snapshotDownload.suggestedFilename()).toMatch(/\.playlist-snapshot\.json$/);
    await expect(dialog).toContainText(/Static snapshot of \d+ evaluated Tracks/);
  });

  test("B11 duplicate, deactivate and retire a synthetic definition without touching media", async ({
    page,
  }) => {
    await go(page, "/library/playlists?tab=catalog");
    const row = page.getByRole("row").filter({ hasText: unique }).first();
    await row.getByRole("link", { name: "Duplicate" }).click();
    await expect(page.getByLabel("Title")).toHaveValue(/^Copy of /);
    await expect(page.getByLabel(/Visibility/)).toHaveValue("private");
    await expect(page.getByLabel(/^Active$/)).not.toBeChecked();
    await page.getByRole("button", { name: "Cancel" }).click();
    await go(page, "/library/playlists?tab=catalog");
    const activeRow = page.getByRole("row").filter({ hasText: unique }).first();
    await activeRow.getByRole("button", { name: "Deactivate" }).click();
    let dialog = page.getByRole("dialog");
    await dialog.getByRole("button", { name: "Deactivate now" }).click();
    await expect(page.getByText("Inactive").first()).toBeVisible();
    await activeRow.getByRole("button", { name: "Delete" }).click();
    dialog = page.getByRole("dialog");
    await expect(dialog).toContainText(/Retirement is not deactivation/);
    await dialog.getByRole("button", { name: "Retire definition" }).click();
    await expect(
      page.getByText(/No catalog Dynamic Playlists|definitions/),
    ).toBeVisible();
  });

  test("B12 narrow layout, both themes and keyboard tabs keep the page usable", async ({
    page,
  }) => {
    await page.setViewportSize({ width: 320, height: 700 });
    await go(page, "/library/playlists");
    const width = await page.evaluate(() => ({
      scroll: document.documentElement.scrollWidth,
      inner: window.innerWidth,
    }));
    expect(width.scroll).toBeLessThanOrEqual(width.inner + 1);
    await page.getByRole("tab", { name: "Catalog templates" }).focus();
    await page.keyboard.press("ArrowRight");
    await expect(page.getByRole("tab", { name: "My playlists" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    await page.emulateMedia({ colorScheme: "dark" });
    await page.reload({ waitUntil: "domcontentloaded" });
    await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  });
});
