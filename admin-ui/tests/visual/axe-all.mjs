import { chromium } from "@playwright/test";
import AxeBuilder from "@axe-core/playwright";
import { writeFile } from "node:fs/promises";
import { ROUTES } from "./routes.mjs";

const base = "http://localhost:5173/admin";
const browser = await chromium.launch();
const report = {
  schema: "melodee-admin-ui-axe-report/1",
  generatedAt: new Date().toISOString(),
  standard: "wcag2a,wcag2aa,wcag21a,wcag21aa,wcag22aa",
  seriousOrCritical: 0,
  routes: [],
};

for (const theme of ["light", "dark"]) {
  for (const [name, route] of ROUTES) {
    const context = await browser.newContext({
      viewport: { width: 1440, height: 1080 },
    });
    if (theme === "dark") {
      await context.addInitScript(() =>
        localStorage.setItem("melodee-admin-ui.appearance", "dark"),
      );
    }
    if (name === "auth-handoff") {
      await context.addCookies([
        { name: "mock_session", value: "anon", domain: "localhost", path: "/" },
        { name: "mock_scenario", value: "expired", domain: "localhost", path: "/" },
      ]);
    }
    const page = await context.newPage();
    const pageErrors = [];
    page.on("pageerror", (error) => pageErrors.push(error.message));
    await page.goto(`${base}${route}`, {
      waitUntil: "domcontentloaded",
      timeout: 30_000,
    });
    await page.waitForTimeout(700);
    const results = await new AxeBuilder({ page })
      .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
      .analyze();
    const violations = results.violations.map((violation) => ({
      id: violation.id,
      impact: violation.impact,
      help: violation.help,
      nodes: violation.nodes.slice(0, 5).map((node) => node.target),
    }));
    const serious = violations.filter(
      (violation) => violation.impact === "serious" || violation.impact === "critical",
    );
    report.seriousOrCritical += serious.length;
    report.routes.push({
      theme,
      name,
      route,
      pageErrors,
      violations,
      seriousOrCritical: serious.length,
    });
    if (serious.length > 0 || pageErrors.length > 0) {
      console.log(
        `FAIL ${theme} ${name}: ${JSON.stringify(serious)} ${JSON.stringify(pageErrors)}`,
      );
    }
    await context.close();
  }
}
await browser.close();
await writeFile(
  "design/evidence/implementation/accessibility-audit.json",
  `${JSON.stringify(report, null, 2)}\n`,
);
console.log(
  `axe: ${report.routes.length} route/theme combinations, ${report.seriousOrCritical} serious/critical violation(s)`,
);
process.exit(report.seriousOrCritical === 0 ? 0 : 1);
