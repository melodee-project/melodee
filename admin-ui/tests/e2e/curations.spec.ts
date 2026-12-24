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
});
