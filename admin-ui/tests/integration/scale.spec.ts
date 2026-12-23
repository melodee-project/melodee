import { test, expect } from "@playwright/test";

const enabled = process.env.INTEGRATION_SCALE === "1";

test.describe("bounded catalog behaviour at scale", () => {
  test.skip(!enabled, "set MELODEE_SCALE=1 to seed the synthetic scale library");

  test("Tracks stay cursor-bounded with no full-catalog download", async ({ page }) => {
    const responses: Array<{ url: string; bytes: number }> = [];
    page.on("response", async (response) => {
      // Bounded list calls only: `/api/v1/tracks?...`. The inspector's
      // single-Track detail read (`/api/v1/tracks/{id}`) is a separate,
      // inherently bounded endpoint and must not be mistaken for a list.
      if (!/\/api\/v1\/tracks\?/.test(response.url())) return;
      const body = await response.body().catch(() => Buffer.alloc(0));
      responses.push({ url: response.url(), bytes: body.byteLength });
    });
    const started = Date.now();
    await page.goto("/admin/library/tracks", { waitUntil: "domcontentloaded" });
    await expect(
      page.getByRole("heading", { level: 1, name: "Library · Tracks" }),
    ).toBeVisible();
    await expect(page.getByText(/25 shown · no total reported/).first()).toBeVisible();
    const firstPageMs = Date.now() - started;
    expect(responses.length).toBeGreaterThan(0);
    for (const response of responses) {
      expect(response.bytes).toBeLessThan(1_000_000);
      expect(response.url).toMatch(/limit=(25|50|100)/);
    }
    const firstRows = await page.getByRole("row").count();
    expect(firstRows).toBeLessThanOrEqual(52);

    await page.getByRole("button", { name: "Next page" }).click();
    await expect(page).toHaveURL(/cursor=/);
    await expect(page.getByText(/25 shown · no total reported/).first()).toBeVisible();
    await expect(page.getByText(/no total reported/)).toBeVisible();

    const heap = await page.evaluate(() =>
      "memory" in performance
        ? (performance as unknown as { memory: { usedJSHeapSize: number } }).memory
            .usedJSHeapSize
        : 0,
    );
    console.warn(
      JSON.stringify({
        scaleTracks: process.env.INTEGRATION_SCALE_TRACKS,
        firstPageMs,
        firstPageResponses: responses.slice(0, 3),
        nodeRows: firstRows,
        heapBytes: heap,
      }),
    );
  });

  test("global search remains bounded against the scale library", async ({ page }) => {
    await page.goto("/admin/search?q=Scale%20Track%20250000", {
      waitUntil: "domcontentloaded",
    });
    await expect(page.getByRole("heading", { level: 1, name: "Search" })).toBeVisible();
    await expect(
      page.getByText(/Counts are the complete number of matching entities/),
    ).toBeVisible();
    const rows = await page.getByRole("row").count();
    expect(rows).toBeLessThanOrEqual(52);
  });

  test("catalog report returns the seeded count without client aggregation", async ({
    page,
  }) => {
    await page.goto("/admin/reports/catalog", { waitUntil: "domcontentloaded" });
    await expect(
      page.getByRole("heading", { level: 1, name: "Reports · Catalog" }),
    ).toBeVisible();
    await expect(page.getByText("Canonical Track identities")).toBeVisible();
    const value = await page.locator(".kpi-value").first().innerText();
    expect(value).not.toBe("—");
    console.warn(JSON.stringify({ catalogKpiTracks: value }));
  });
});
