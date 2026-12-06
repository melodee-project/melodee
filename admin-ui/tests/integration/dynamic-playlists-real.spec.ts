import type { Readable } from "node:stream";

import { test, expect, type Page } from "@playwright/test";

/**
 * API-backed DP-06/DP-07 browser acceptance against the disposable real stack.
 *
 * The fixture Playwright suite intentionally skips these workflows because its
 * mock API does not implement dynamic definition writes. This spec uses the
 * bootstrap administrator, a throwaway PostgreSQL cluster and temporary Storage
 * Volumes created by `tests/integration/run.sh`.
 */
async function authCookies(
  page: Page,
): Promise<Array<{ name: string; value: string }>> {
  const cookies = await page.context().cookies();
  return cookies.map(({ name, value }) => ({ name, value }));
}

async function readDownload(stream: Readable | null): Promise<string> {
  if (!stream) throw new Error("download stream missing");
  const chunks: Buffer[] = [];
  for await (const chunk of stream) chunks.push(Buffer.from(chunk));
  return Buffer.concat(chunks).toString("utf8");
}

test("catalog dynamic playlist create, preview, activate and distinct exports are API-backed", async ({
  page,
}) => {
  test.setTimeout(120_000);
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  const cookies = await authCookies(page);
  const cookieHeader = cookies
    .map((cookie) => `${cookie.name}=${cookie.value}`)
    .join("; ");
  const csrf = decodeURIComponent(
    cookies.find((cookie) => cookie.name === "melodee_csrf")?.value ?? "",
  );
  const origin = new URL(process.env.INTEGRATION_BASE_URL ?? "http://localhost:5174")
    .origin;

  // The seeded tracks contain the word Integration; a title predicate gives a
  // nonempty, synthetic membership without depending on listener preferences.
  const definition = {
    title: `Integration Dynamic ${Date.now()}`,
    description: "Synthetic API-backed browser acceptance.",
    visibility: "public",
    isActive: false,
    mqlVersion: "mql/1",
    mqlQuery: "track.title contains 'Integration'",
    resultPolicy: { order: "title_asc", maxTracks: 10 },
  };
  const created = await page.request.post(
    `${process.env.INTEGRATION_API_BASE}/api/v1/admin/dynamic-playlists`,
    {
      headers: {
        "content-type": "application/json",
        "idempotency-key": crypto.randomUUID(),
        "x-csrf-token": csrf,
        origin,
        cookie: cookieHeader,
      },
      data: definition,
    },
  );
  expect(created.ok(), await created.text()).toBe(true);
  const createdBody = (await created.json()) as {
    playlistId: string;
    revision: number;
  };

  await page.goto(`/admin/library/playlists/${createdBody.playlistId}`, {
    waitUntil: "domcontentloaded",
  });
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  await expect(page.getByText(definition.title).first()).toBeVisible();
  await expect(page.getByText("Inactive").first()).toBeVisible();

  // Metadata-only read did not execute MQL; explicit preview does.
  const before = await page.request.get(
    `${process.env.INTEGRATION_API_BASE}/api/v1/playlist-evaluations/00000000-0000-4000-8000-000000000000`,
    { headers: { cookie: cookieHeader } },
  );
  expect(before.status()).toBe(404);
  await page.getByRole("button", { name: "Preview inactive draft" }).first().click();
  await expect(page.getByText(/result/i).first()).toBeVisible({ timeout: 20_000 });

  // Activate explicitly, then download the portable definition.
  await page.getByRole("button", { name: "Activate", exact: true }).click();
  await page.getByRole("button", { name: "Activate now" }).click();
  await expect(page.getByText("Active").first()).toBeVisible({ timeout: 15_000 });
  const [definitionDownload] = await Promise.all([
    page.waitForEvent("download"),
    page.getByRole("button", { name: "Export definition" }).click(),
  ]);
  const definitionJson = JSON.parse(
    await readDownload(
      (await definitionDownload.createReadStream()) as Readable | null,
    ),
  ) as Record<string, unknown>;
  expect(definitionJson.schema).toBe("melodee-dynamic-playlist/1");
  expect(definitionJson.mqlQuery).toBe("track.title contains 'Integration'");
  expect(definitionJson.resultPolicy).toEqual({ order: "title_asc", maxTracks: 10 });
  expect(definitionDownload.suggestedFilename()).toMatch(/\.dynamic-playlist\.json$/);

  // The evaluated snapshot is complete and distinct from the definition export.
  await page.getByRole("button", { name: "Export snapshot", exact: true }).click();
  await expect(page.getByText("Export evaluated snapshot")).toBeVisible();
  const [snapshotDownload] = await Promise.all([
    page.waitForEvent("download"),
    page.getByRole("button", { name: "Evaluate and download snapshot" }).click(),
  ]);
  const snapshotJson = JSON.parse(
    await readDownload((await snapshotDownload.createReadStream()) as Readable | null),
  ) as { schema: string; kind: string; entries: unknown[] };
  expect(snapshotJson.schema).toBe("melodee-playlist-snapshot/1");
  expect(snapshotJson.kind).toBe("static");
  expect(snapshotJson.entries.length).toBeGreaterThan(0);
  expect(snapshotDownload.suggestedFilename()).toMatch(/\.playlist-snapshot\.json$/);
  await page.getByRole("button", { name: "Close", exact: true }).click();

  // Deactivate, then retire; no protected result is served afterwards.
  await page.getByRole("button", { name: "Deactivate", exact: true }).click();
  await page.getByRole("button", { name: "Deactivate now" }).click();
  await expect(page.getByText("Inactive").first()).toBeVisible({ timeout: 15_000 });
  const retired = await page.request.delete(
    `${process.env.INTEGRATION_API_BASE}/api/v1/admin/dynamic-playlists/${createdBody.playlistId}?revision=3`,
    {
      headers: {
        "x-csrf-token": csrf,
        origin,
        cookie: cookieHeader,
      },
    },
  );
  expect([204, 409]).toContain(retired.status());
  expect(errors).toEqual([]);
});

test("legacy draft JSON imports with explicit source identity", async ({ page }) => {
  test.setTimeout(120_000);
  await page.goto("/admin/library/playlists/import?scope=catalog", {
    waitUntil: "domcontentloaded",
  });
  await expect(
    page.getByRole("heading", { level: 1, name: "Import definition JSON" }),
  ).toBeVisible();
  const draft = JSON.stringify({
    schemaVersion: 2,
    id: "d2d78711-bd46-46a3-8c6d-c9633ee300bc",
    isEnabled: true,
    name: "Integration Draft Favorites",
    comment: "Songs you have favorited (starred).",
    isPublic: true,
    forUserId: null,
    entityType: "songs",
    mqlQuery: "starred:true",
    orderBy: "random",
    songLimit: 100,
  });
  await page.setInputFiles("#import-file", {
    name: "users-starred-songs.json",
    mimeType: "application/json",
    buffer: Buffer.from(draft, "utf8"),
  });
  await expect(page.getByLabel(/Legacy source namespace/)).toHaveValue("legacy-csharp");
  await page.getByLabel(/Legacy source instance/).fill("e2e-dynamic-import");
  await page.getByRole("button", { name: "Preview plan" }).click();
  await expect(page.getByText("preference.favorite = true")).toBeVisible({
    timeout: 20_000,
  });
  await page.getByRole("button", { name: "Apply reviewed plan" }).click();
  await expect(page).toHaveURL(/\/admin\/library\/playlists\/[0-9a-f-]{36}$/, {
    timeout: 20_000,
  });
  await expect(page.getByText("Integration Draft Favorites").first()).toBeVisible();
  await expect(page.getByText("Active").first()).toBeVisible();
});
