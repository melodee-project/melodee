import { chromium } from "@playwright/test";
import { ROUTES } from "./routes.mjs";

const base = "http://localhost:5173/admin";
const browser = await chromium.launch();
const failures = [];
for (const [width, height] of [
  [1440, 1080],
  [768, 1024],
  [390, 844],
]) {
  for (const [name, route] of ROUTES) {
    const context = await browser.newContext({ viewport: { width, height } });
    if (name === "auth-handoff") {
      await context.addCookies([
        { name: "mock_session", value: "anon", domain: "localhost", path: "/" },
        { name: "mock_scenario", value: "expired", domain: "localhost", path: "/" },
      ]);
    }
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (error) => errors.push(error.message));
    await page.goto(`${base}${route}`, {
      waitUntil: "domcontentloaded",
      timeout: 30_000,
    });
    await page.waitForTimeout(500);
    const size = await page.evaluate(() => ({
      scroll: document.documentElement.scrollWidth,
      inner: window.innerWidth,
    }));
    if (size.scroll > size.inner + 1 || errors.length) {
      failures.push({ width, name, route, size, errors });
      console.log(
        `FAIL ${width} ${name} ${JSON.stringify(size)} ${JSON.stringify(errors)}`,
      );
    }
    await context.close();
  }
}
await browser.close();
console.log(
  `${failures.length} overflow/page-error failures across ${ROUTES.length * 3} checks`,
);
process.exit(failures.length === 0 ? 0 : 1);
