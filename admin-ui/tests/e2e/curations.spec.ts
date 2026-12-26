import { test, expect } from "@playwright/test";
import { expectShell, go, setScenario } from "./support";

const CURATION = "/library/curations/d65ee48c-0000-4000-8000-000000001100";

test.describe("curation management and reports", () => {
  test("curation detail keeps keyboard tabs, artwork fallback and 200% reflow", async ({
    page,
  }) => {
    await page.route("**/api/v1/artworks/curation/**", (route) =>
      route.fulfill({ status: 404 }),
    );
    await go(page, CURATION);
    await expectShell(page);
    await expect(
      page.getByRole("heading", {
        level: 1,
        name: "Test Curation with a Deliberately Long Editorial Title for Narrow Screens",
      }),
    ).toBeVisible();
    await expect(page.locator(".cover-placeholder").first()).toBeVisible();

    const allReleases = page.getByRole("tab", { name: /All releases/ });
    await allReleases.focus();
    await page.keyboard.press("ArrowRight");
    await expect(page.getByRole("tab", { name: /In library/ })).toHaveAttribute(
      "aria-selected",
      "true",
    );

    await page.setViewportSize({ width: 720, height: 540 });
    const width = await page.evaluate(() => ({
      scroll: document.documentElement.scrollWidth,
      inner: window.innerWidth,
    }));
    expect(width.scroll).toBeLessThanOrEqual(width.inner + 1);
  });

  test("reports-only session keeps Curation management denied", async ({
    context,
    page,
  }) => {
    await setScenario(context, "reports-only");
    await go(page, "/reports/acclaim");
    await expectShell(page);
    await expect(
      page.getByRole("heading", { level: 1, name: "Acclaim" }),
    ).toBeVisible();
    await expect(
      page.getByRole("link", { name: "Curations", exact: true }),
    ).toHaveCount(0);
  });

  test("stale qualification policy save surfaces the server conflict", async ({
    context,
    page,
  }) => {
    await setScenario(context, "conflict");
    await go(page, "/library/curations/sources");
    await expect(
      page.getByRole("heading", { level: 1, name: "Curation sources" }),
    ).toBeVisible();
    await page.getByRole("button", { name: "Save policy" }).click();
    await expect(page.getByText("Policy not saved")).toBeVisible();
  });

  test("curation filters apply top-rank and missing predicates with score sort and grid", async ({
    page,
  }) => {
    await go(page, CURATION);
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    await expect(page.locator("tbody tr")).toHaveCount(10);

    await page.getByLabel("Limit to the top ranks").fill("10");
    await page.getByRole("tab", { name: /Missing/ }).click();
    await page.getByLabel("Sort releases").click();
    await page.getByRole("option", { name: "Acclaim" }).click();
    await expect(page).toHaveURL(/rankLte=10/);
    await expect(page).toHaveURL(/tab=missing/);
    await expect(page).toHaveURL(/sort=score/);
    await expect(page.locator("tbody tr")).toHaveCount(4);

    await page.getByRole("button", { name: "Grid" }).click();
    await expect(page).toHaveURL(/view=grid/);
    await page.reload({ waitUntil: "domcontentloaded" });
    await expect(page).toHaveURL(/rankLte=10/);
    await expect(page).toHaveURL(/view=grid/);
    await page.getByRole("button", { name: "Clear filters" }).click();
    await expect(page).not.toHaveURL(/rankLte/);
    await expect(page).not.toHaveURL(/tab=missing/);
    await expect(page).not.toHaveURL(/sort=score/);
  });

  test("curation import blocks publishing on diagnostics, preserves text on Edit input, and publishes clean input", async ({
    page,
  }) => {
    await go(page, "/library/curations/import");
    await expectShell(page);
    await expect(
      page.getByRole("heading", { level: 1, name: "Import a Curation" }),
    ).toBeVisible();

    const dirtyPaste =
      "Rank|Artist|Release|Year\n1|Dream Theater|Scenes from a Memory|1999\n55|Opeth|Deliverance & Damnation|2002-2003\n";
    await page.getByRole("combobox", { name: "Input" }).click();
    await page.getByRole("option", { name: "Paste text" }).click();
    await page.getByLabel(/Pasted list/i).fill(dirtyPaste);
    await page.getByRole("button", { name: "Create draft" }).click();

    await expect(page.getByRole("heading", { name: "Staged draft" })).toBeVisible();
    await expect(page.getByText("Scenes from a Memory")).toBeVisible();
    await expect(page.getByText("Deliverance & Damnation")).toBeVisible();
    await expect(page.getByText(/invalid_year/)).toBeVisible();
    await expect(page.getByRole("button", { name: "Publish revision" })).toBeDisabled();

    await page.getByRole("button", { name: "Edit input" }).click();
    const pasteBox = page.getByLabel(/Pasted list/i);
    await expect(pasteBox).toHaveValue(dirtyPaste);
    await pasteBox.fill(
      "Rank|Artist|Release|Year\n1|Dream Theater|Scenes from a Memory|1999\n2|Opeth|Blackwater Park|2001\n",
    );
    await page.getByRole("button", { name: "Create draft" }).click();

    await expect(page.getByText("Blackwater Park")).toBeVisible();
    const publishButton = page.getByRole("button", { name: "Publish revision" });
    await expect(publishButton).toBeEnabled();
    await publishButton.click();
    await expect(page.getByRole("link", { name: "Open the Curation" })).toBeVisible();
  });

  test("unmatched releases render placeholder instead of curation cover in table and grid", async ({
    page,
  }) => {
    const oneByOnePng = Buffer.from(
      "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+X2dIAAAAASUVORK5CYII=",
      "base64",
    );
    await page.route("**/api/v1/artworks/curation/**", (route) =>
      route.fulfill({ status: 200, contentType: "image/png", body: oneByOnePng }),
    );
    await page.route(
      "**/api/v1/artworks/release/00000000-0000-4000-8000-000000000301",
      (route) =>
        route.fulfill({ status: 200, contentType: "image/png", body: oneByOnePng }),
    );
    await page.route("**/api/v1/admin/artworks*", async (route) => {
      const url = new URL(route.request().url());
      if (url.searchParams.get("ownerKind") === "curation") {
        await route.fulfill({
          status: 200,
          contentType: "application/json",
          body: JSON.stringify({
            items: [
              {
                id: "90000000-0000-4000-8000-000000000101",
                ownerKind: "curation",
                ownerId: "d65ee48c-0000-4000-8000-000000001100",
                revision: 1,
                role: "primary",
                purpose: "other",
                sourceKind: "upload",
                contentDigest: "a".repeat(64),
                width: 600,
                height: 600,
                mediaType: "image/webp",
                byteSize: 4096,
                storageVolumeId: null,
                relativePath: "artworks/curation/d65ee48c.webp",
                createdAtMillis: 1798156800000,
                retiredAtMillis: null,
                current: true,
                original: true,
                derivativeCount: 3,
              },
            ],
            nextCursor: null,
          }),
        });
        return;
      }
      await route.continue();
    });
    await page.route("**/api/v1/admin/curations/*/entries*", async (route) => {
      const response = await route.fetch();
      const payload = await response.json();
      if (Array.isArray(payload.entries) && payload.entries.length > 1) {
        payload.entries[0].releaseId = "00000000-0000-4000-8000-000000000301";
        payload.entries[0].status = "in_library";
        payload.entries[0].preference = "neutral";
        payload.entries[1].releaseId = null;
        payload.entries[1].status = "missing";
        payload.entries[1].preference = "neutral";
      }
      await route.fulfill({ response, json: payload });
    });

    await go(page, CURATION);
    await expectShell(page);
    await expect(
      page.locator('.curation-collage.single img[src*="/api/v1/artworks/curation/"]'),
    ).toBeVisible();

    const table = page.locator("tbody");
    await expect(table.locator(".cover-placeholder").first()).toBeVisible();
    await expect(
      table.locator(
        'img[src="/api/v1/artworks/release/00000000-0000-4000-8000-000000000301"]',
      ),
    ).toBeVisible();
    await expect(
      page.locator('.curation-collage.single img[src*="/api/v1/artworks/curation/"]'),
    ).toBeVisible();
    await expect(table.locator('img[src*="/api/v1/artworks/curation/"]')).toHaveCount(
      0,
    );
    const firstRow = table.locator("tr").nth(0);
    await expect(
      firstRow.locator(
        'a[href$="/library/releases/00000000-0000-4000-8000-000000000301"]',
      ),
    ).toBeVisible();
    await expect(firstRow.getByRole("button", { name: /wanted/i })).toHaveCount(0);

    const secondRow = table.locator("tr").nth(1);
    await expect(secondRow.locator('a[href*="/library/releases/"]')).toHaveCount(0);
    await expect(secondRow.getByRole("button", { name: "Mark wanted" })).toBeVisible();

    await page.getByRole("button", { name: "Grid" }).click();
    const grid = page.locator(".curation-grid");
    await expect(grid.locator(".cover-placeholder").first()).toBeVisible();
    await expect(
      grid.locator(
        'img[src="/api/v1/artworks/release/00000000-0000-4000-8000-000000000301"]',
      ),
    ).toBeVisible();
    await expect(
      grid.locator('a[href$="/library/releases/00000000-0000-4000-8000-000000000301"]'),
    ).toBeVisible();
    await expect(grid.locator('img[src*="/api/v1/artworks/curation/"]')).toHaveCount(0);
  });

  test("editing curation metadata pre-fills current values and saves cleanly", async ({
    page,
  }) => {
    let patchPayload: Record<string, unknown> | null = null;
    await page.route("**/api/v1/admin/curations/*", async (route) => {
      if (route.request().method() === "PATCH") {
        patchPayload = route.request().postDataJSON() as Record<string, unknown>;
        await route.fulfill({
          status: 200,
          contentType: "application/json",
          body: JSON.stringify({
            curationId: "d65ee48c-0000-4000-8000-000000001100",
          }),
        });
        return;
      }
      await route.continue();
    });

    await go(page, CURATION);
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    await page.getByRole("button", { name: "Edit metadata & weight" }).click();

    const titleInput = page.getByRole("textbox", { name: "Title", exact: true });
    const weightInput = page.getByRole("textbox", { name: "Weight", exact: true });
    await expect(titleInput).toHaveValue(
      "Test Curation with a Deliberately Long Editorial Title for Narrow Screens",
    );
    await expect(weightInput).toHaveValue("1.0000");

    await titleInput.fill("500 Greatest Progressive Metal Albums");
    await page
      .getByRole("textbox", { name: "Description", exact: true })
      .fill("Progressive Metal favorites.");
    await page.getByRole("button", { name: "Save metadata" }).click();

    await expect
      .poll(() => patchPayload)
      .toMatchObject({
        title: "500 Greatest Progressive Metal Albums",
        description: "Progressive Metal favorites.",
        weight: "1.0000",
      });
  });

  test("recheck missing button triggers curation reconciliation and shows status", async ({
    page,
  }) => {
    let reconcilePayload: Record<string, unknown> | null = null;
    await page.route("**/api/v1/admin/curations/reconcile", async (route) => {
      reconcilePayload = route.request().postDataJSON() as Record<string, unknown>;
      await route.fulfill({
        status: 200,
        contentType: "application/json",
        body: JSON.stringify({
          mode: "reconcile",
          preview: false,
          activeCurations: 1,
          jobId: "01930000-0000-7000-8000-000000009999",
        }),
      });
    });

    await go(page, CURATION);
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    await page.getByRole("button", { name: "Recheck missing" }).click();

    await expect.poll(() => reconcilePayload).toEqual({ preview: false });
    await expect(page.getByText(/Recheck (started|complete)/)).toBeVisible();
  });

  test("curations index recheck missing button triggers reconciliation for curations with missing releases", async ({
    page,
  }) => {
    let reconcilePayload: Record<string, unknown> | null = null;
    await page.route("**/api/v1/admin/curations", async (route) => {
      const response = await route.fetch();
      const payload = await response.json();
      if (Array.isArray(payload) && payload.length > 0) {
        payload[0].missing = 4;
      }
      await route.fulfill({ response, json: payload });
    });
    await page.route("**/api/v1/admin/curations/reconcile", async (route) => {
      reconcilePayload = route.request().postDataJSON() as Record<string, unknown>;
      await route.fulfill({
        status: 200,
        contentType: "application/json",
        body: JSON.stringify({
          mode: "reconcile",
          preview: false,
          activeCurations: 1,
          jobId: "01930000-0000-7000-8000-000000009998",
        }),
      });
    });

    await go(page, "/library/curations");
    await expect(
      page.getByRole("heading", { level: 1, name: "Curations" }),
    ).toBeVisible();
    await page.getByRole("button", { name: "Recheck missing" }).click();

    await expect.poll(() => reconcilePayload).toEqual({ preview: false });
    await expect(page.getByText(/Recheck (started|complete)/)).toBeVisible();
  });
});
