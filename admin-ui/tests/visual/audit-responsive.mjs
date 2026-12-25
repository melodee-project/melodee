import { chromium } from "@playwright/test";
const base = "http://localhost:5173/admin";
const routes = [
  ["overview", "/"],
  ["curations", "/library/curations"],
  ["curation-detail", "/library/curations/d65ee48c-0000-4000-8000-000000001100"],
  ["curation-import", "/library/curations/import"],
  ["curation-sources", "/library/curations/sources"],
  ["curation-reviews", "/library/curations/reviews"],
  ["report-acclaim", "/reports/acclaim"],
  ["report-curations", "/reports/curations"],
  ["tracks", "/library/tracks"],
  ["track-detail", "/library/tracks/cdab8924-0000-4000-8000-000000000100"],
  ["jobs", "/operations/jobs"],
  ["job-detail", "/operations/jobs/d20536d8-0000-4000-8000-000000000600?action=cancel"],
  ["reports", "/reports/ingestion"],
  ["accounts", "/access/accounts"],
  [
    "account-action",
    "/access/accounts/3b07d244-0000-4000-8000-000000000900?action=disable",
  ],
  ["merge", "/corrections/merge?source=cdab8924-0000-4000-8000-000000000100"],
  ["asset-move", "/storage/assets/0459adb4-0000-4000-8000-000000000500?action=move"],
  ["system", "/system/status"],
  ["prefs", "/settings/notifications"],
];
const viewports = [
  [1440, 1080],
  [1280, 800],
  [1024, 768],
  [768, 1024],
  [390, 844],
];
const browser = await chromium.launch();
for (const [name, route] of routes) {
  for (const [width, height] of viewports) {
    const context = await browser.newContext({ viewport: { width, height } });
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (err) => errors.push(err.message));
    await page.goto(`${base}${route}`, { waitUntil: "domcontentloaded" });
    await page.waitForTimeout(1200);
    const overflow = await page.evaluate(() => ({
      scrollWidth: document.documentElement.scrollWidth,
      innerWidth: window.innerWidth,
      bodyScroll: document.body.scrollWidth,
    }));
    const horizontal = overflow.scrollWidth > overflow.innerWidth + 1;
    const menuVisible = await page
      .locator(".mobile-drawer")
      .isVisible()
      .catch(() => false);
    if (horizontal || errors.length) {
      console.log(
        `FAIL ${name} ${width}x${height} overflow=${JSON.stringify(overflow)} errors=${JSON.stringify(errors)}`,
      );
    } else {
      console.log(`ok ${name} ${width}x${height} menu=${menuVisible}`);
    }
    if (width === 390) {
      await page.screenshot({ path: `/tmp/mobile-${name}.png`, fullPage: true });
    }
    if (width === 1440) {
      await page.screenshot({ path: `/tmp/desk-${name}.png`, fullPage: true });
    }
    await context.close();
  }
}
// dark mode
const context = await browser.newContext({ viewport: { width: 1440, height: 1080 } });
await context.addInitScript(() =>
  localStorage.setItem("melodee-admin-ui.appearance", "dark"),
);
const page = await context.newPage();
for (const [name, route] of [
  ["overview", "/"],
  ["tracks", "/library/tracks"],
  ["track-detail", "/library/tracks/cdab8924-0000-4000-8000-000000000100"],
  ["reports", "/reports/ingestion"],
]) {
  await page.goto(`${base}${route}`, { waitUntil: "domcontentloaded" });
  await page.waitForTimeout(1200);
  console.log(
    "theme",
    await page.evaluate(() => document.documentElement.dataset.theme),
  );
  await page.screenshot({ path: `/tmp/dark-${name}.png`, fullPage: true });
}
await browser.close();
