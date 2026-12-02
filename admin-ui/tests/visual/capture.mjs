import { chromium } from "@playwright/test";
import { mkdir, writeFile } from "node:fs/promises";
import { execSync } from "node:child_process";

const base = "http://localhost:5173/admin";
import { RESPONSIVE, ROUTES } from "./routes.mjs";

const root = "design/evidence/screenshots";
await mkdir(`${root}/light`, { recursive: true });
await mkdir(`${root}/dark`, { recursive: true });
await mkdir(`${root}/responsive`, { recursive: true });

const revision = execSync("git rev-parse HEAD", { encoding: "utf8" }).trim();
const manifest = {
  schema: "melodee-admin-ui-screenshot-manifest/1",
  capturedAt: new Date().toISOString(),
  fixture: "tests/fixtures/mock-api.mjs (test-only synthetic data)",
  scenario: "ready",
  scenarioNotes:
    "authorization standalone states are captured by the dedicated authentication-boundary evidence run, not as in-shell routes",
  frontendRevision: revision,
  frontendDirty:
    execSync("git status --porcelain", { encoding: "utf8" }).trim().length > 0,
  api: {
    commit: "f77dba9ea1b85bece26cb72b19088f3f41087371",
    contractVersion: "1.0.0",
    sha256: "98abbf13982c2ee9bcfccc3a0848b0002308467edefa169c4c79e952cf462f34",
  },
  entries: [],
};

const browser = await chromium.launch();
const errors = [];

async function capture(theme, name, route, viewport, file, extraContext) {
  const context = await browser.newContext({ viewport });
  if (theme === "dark") {
    await context.addInitScript(() =>
      localStorage.setItem("melodee-admin-ui.appearance", "dark"),
    );
  }
  if (theme === "light") {
    await context.addInitScript(() =>
      localStorage.setItem("melodee-admin-ui.appearance", "light"),
    );
  }
  if (extraContext === "anonymous") {
    await context.addCookies([
      { name: "mock_session", value: "anon", domain: "localhost", path: "/" },
      { name: "mock_scenario", value: "expired", domain: "localhost", path: "/" },
    ]);
  }
  const page = await context.newPage();
  page.on("pageerror", (error) => errors.push(`${name}: ${error.message}`));
  page.on("console", (message) => {
    // The anonymous handoff intentionally attempts protected reads and receives
    // 401s from the API; those are the expected state, not an app failure.
    if (message.type() === "error" && name !== "auth-handoff") {
      errors.push(`${name}: ${message.text()}`);
    }
  });
  const response = await page.goto(`${base}${route}`, {
    waitUntil: "domcontentloaded",
    timeout: 30_000,
  });
  if (!response || response.status() >= 400) {
    errors.push(`${name}: navigation status ${response?.status() ?? "none"}`);
  }
  await page.waitForTimeout(1000);
  await page.screenshot({ path: file, fullPage: true });
  manifest.entries.push({
    name,
    route,
    theme,
    viewport: `${viewport.width}x${viewport.height}`,
    file,
  });
  await context.close();
}

for (const [name, route] of ROUTES) {
  await capture(
    "light",
    name,
    route,
    { width: 1440, height: 1080 },
    `${root}/light/${name}.png`,
    name === "auth-handoff" ? "anonymous" : undefined,
  );
  await capture(
    "dark",
    name,
    route,
    { width: 1440, height: 1080 },
    `${root}/dark/${name}.png`,
    name === "auth-handoff" ? "anonymous" : undefined,
  );
}

// The credential-issued state requires a real issue response; capture it in both
// themes before any refresh so the one-time secret is visible only in this view.
for (const theme of ["light", "dark"]) {
  const context = await browser.newContext({ viewport: { width: 1440, height: 1080 } });
  if (theme === "dark") {
    await context.addInitScript(() =>
      localStorage.setItem("melodee-admin-ui.appearance", "dark"),
    );
  }
  const page = await context.newPage();
  page.on("pageerror", (error) => errors.push(`credential-issued: ${error.message}`));
  await page.goto(`${base}/integrations/automation/new`, {
    waitUntil: "domcontentloaded",
  });
  await page.getByLabel(/^Name/).fill("fixture-reporting");
  await page.getByLabel(/^Purpose/).fill("screenshot fixture only");
  await page.getByRole("button", { name: "Issue credential" }).click();
  await page.getByTestId("one-time-secret").waitFor({ state: "visible" });
  await page.waitForTimeout(300);
  const file = `${root}/${theme}/credential-issued.png`;
  await page.screenshot({ path: file, fullPage: true });
  manifest.entries.push({
    name: "credential-issued",
    route: "/integrations/automation?state=issued",
    theme,
    viewport: "1440x1080",
    file,
    note: "ephemeral synthetic fixture secret; never a real credential",
  });
  await context.close();
}

for (const [width, height] of [
  [1280, 800],
  [1024, 768],
  [768, 1024],
  [390, 844],
]) {
  for (const [name, route] of RESPONSIVE) {
    await capture(
      "light",
      `${name}-${width}`,
      route,
      { width, height },
      `${root}/responsive/${name}-${width}x${height}.png`,
    );
  }
}

await writeFile(`${root}/manifest.json`, `${JSON.stringify(manifest, null, 2)}\n`);
await browser.close();
if (errors.length > 0) {
  console.error(JSON.stringify(errors.slice(0, 20), null, 1));
  process.exit(1);
}
console.log(`captured ${manifest.entries.length} screenshots`);
