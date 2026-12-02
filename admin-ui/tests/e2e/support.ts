import type { BrowserContext, Page } from "@playwright/test";
import { expect } from "@playwright/test";

export const T = "cdab8924-0000-4000-8000-000000000100";
export const A = "9b571248-0000-4000-8000-000000000200";
export const R = "69029b6c-0000-4000-8000-000000000300";
export const V = "36ae2490-0000-4000-8000-000000000400";
export const AS = "0459adb4-0000-4000-8000-000000000500";
export const J = "d20536d8-0000-4000-8000-000000000600";
export const J2 = "703cb089-0000-4000-8000-000000000601";
export const AC = "3b07d244-0000-4000-8000-000000000900";
export const AC1 = "0f0e5e8c-0000-4000-8000-000000000901";

export async function setScenario(
  context: BrowserContext,
  name: string,
): Promise<void> {
  await context.addCookies([
    { name: "mock_scenario", value: name, domain: "localhost", path: "/" },
  ]);
}

export async function resetScenario(context: BrowserContext): Promise<void> {
  await context.addCookies([
    { name: "mock_scenario", value: "ready", domain: "localhost", path: "/" },
  ]);
}

export async function setSession(
  context: BrowserContext,
  state: "active" | "anon",
): Promise<void> {
  await context.addCookies([
    { name: "mock_session", value: state, domain: "localhost", path: "/" },
  ]);
}

export async function go(page: Page, path: string): Promise<void> {
  await page.goto(`/admin${path}`, { waitUntil: "domcontentloaded" });
}

export async function expectShell(page: Page): Promise<void> {
  await expect(page.locator("header.shell-header")).toBeVisible();
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
}
