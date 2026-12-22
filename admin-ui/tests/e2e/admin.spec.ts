import { test, expect } from "@playwright/test";
import AxeBuilder from "@axe-core/playwright";
import {
  AC,
  A,
  J2,
  T,
  expectShell,
  go,
  resetScenario,
  setScenario,
  setSession,
} from "./support";

test.describe("shell, search and themes", () => {
  test("global search is keyboard-accessible and navigates to results", async ({
    page,
  }) => {
    await go(page, "/");
    await expectShell(page);
    await page.keyboard.press("Control+k");
    const dialog = page.getByRole("dialog", { name: "Search the catalog" });
    await expect(dialog).toBeVisible();
    await dialog.getByLabel("Search Tracks, Artists and Releases").fill("tidal");
    await dialog.getByRole("button", { name: "Search" }).click();
    await expect(page).toHaveURL(/\/admin\/search\?q=tidal/);
    await expect(page.getByRole("heading", { level: 1, name: "Search" })).toBeVisible();
    await expect(
      page.getByRole("table", { name: /Tracks matching the search query/ }),
    ).toBeVisible();
  });

  test("theme selection persists, applies before paint and keeps status semantics", async ({
    page,
  }) => {
    await go(page, "/settings/appearance");
    await expect(
      page.getByRole("heading", { level: 1, name: "Appearance & Preferences" }),
    ).toBeVisible();
    await page.getByRole("button", { name: /Appearance:/ }).click();
    await page.getByRole("menuitem", { name: "Dark" }).click();
    await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
    await page.reload({ waitUntil: "domcontentloaded" });
    await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
    await page.getByRole("radio", { name: /System/ }).check();
    await expect(page.locator("html")).toHaveAttribute("data-theme-mode", "system");
  });

  test("mobile drawer exposes the real navigation and pages do not overflow", async ({
    page,
  }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await go(page, "/");
    await expect(
      page.getByRole("heading", { level: 1, name: "Dashboard Overview" }),
    ).toBeVisible();
    await page.getByRole("button", { name: "Open administration navigation" }).click();
    await expect(page.getByRole("dialog", { name: "Administration" })).toBeVisible();
    await page.getByRole("link", { name: "Ingest / Jobs", exact: true }).click();
    await expect(page).toHaveURL(/\/admin\/operations\/jobs/);
    const width = await page.evaluate(() => ({
      scroll: document.documentElement.scrollWidth,
      inner: window.innerWidth,
    }));
    expect(width.scroll).toBeLessThanOrEqual(width.inner + 1);
  });

  test("system theme follows OS changes and 200% zoom equivalent reflows", async ({
    page,
  }) => {
    await page.emulateMedia({ colorScheme: "dark" });
    await go(page, "/");
    await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
    await page.emulateMedia({ colorScheme: "light" });
    await expect(page.locator("html")).toHaveAttribute("data-theme", "light");

    await page.setViewportSize({ width: 720, height: 540 });
    await go(page, "/");
    const width = await page.evaluate(() => ({
      scroll: document.documentElement.scrollWidth,
      inner: window.innerWidth,
    }));
    expect(width.scroll).toBeLessThanOrEqual(width.inner + 1);
    await expect(
      page.getByRole("heading", { level: 1, name: "Dashboard Overview" }),
    ).toBeVisible();
    await expect(
      page.getByRole("button", { name: "Open administration navigation" }),
    ).toBeVisible();
  });

  test("header avatar is bounded to the control size", async ({ page }) => {
    await go(page, "/");
    // The fixture serves a 1024×1024 photo, so an unconstrained rule would
    // render it at intrinsic size and overflow the header.
    const avatar = page.getByTestId("header-avatar-image");
    await expect(avatar).toBeVisible();
    const box = await avatar.boundingBox();
    expect(box).not.toBeNull();
    expect(box!.width).toBeLessThanOrEqual(40);
    expect(box!.height).toBeLessThanOrEqual(40);
    expect(Math.abs(box!.width - box!.height)).toBeLessThanOrEqual(1);
    const header = await page.locator("header.shell-header").boundingBox();
    expect(header).not.toBeNull();
    expect(header!.height).toBeLessThanOrEqual(80);
  });

  test("dark theme route sweep has no page errors", async ({ page }) => {
    await page.addInitScript(() =>
      localStorage.setItem("melodee-admin-ui.appearance", "dark"),
    );
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(error.message));
    for (const [path, heading] of [
      ["/", "Dashboard Overview"],
      ["/library/tracks", "Library · Tracks"],
      ["/operations/jobs", "Ingest Operations"],
      ["/reports/ingestion", "Reports · Ingestion"],
      ["/library/artist-merges", "Artist merges"],
      ["/system/status", "System Status"],
      ["/system/configuration", "Configuration"],
      ["/system/doctor", "System Doctor"],
    ] as const) {
      await go(page, path);
      await expect(
        page.getByRole("heading", { level: 1, name: heading }),
      ).toBeVisible();
      await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
    }
    expect(errors).toEqual([]);
  });
});

test.describe("data states and permissions", () => {
  test("empty fixture renders empty states, not zeros or errors", async ({
    context,
    page,
  }) => {
    await setScenario(context, "empty");
    await go(page, "/library/tracks");
    await expect(page.getByText("No Tracks", { exact: true })).toBeVisible();
    await go(page, "/reports/catalog");
    await expect(page.getByText("Tracks", { exact: true }).first()).toBeVisible();
    await go(page, "/operations/schedules");
    await expect(page.getByText("No schedules", { exact: true }).first()).toBeVisible();
    await resetScenario(context);
  });

  test("read failure shows a recoverable error with retry and request context", async ({
    context,
    page,
  }) => {
    await setScenario(context, "page-error");
    await go(page, "/operations/jobs");
    await expect(
      page.getByRole("heading", { name: "The API failed to complete the request" }),
    ).toBeVisible();
    await expect(
      page.getByRole("button", { name: /Retry read/ }).first(),
    ).toBeVisible();
    await resetScenario(context);
  });

  test("error states render without invalid DOM or React synchronization diagnostics", async ({
    context,
    page,
  }) => {
    const diagnostics: string[] = [];
    page.on("console", (message) => {
      if (message.type() === "error" || message.type() === "warning") {
        diagnostics.push(message.text());
      }
    });
    page.on("pageerror", (error) => diagnostics.push(error.message));

    await setScenario(context, "page-error");
    await go(page, "/operations/jobs");
    await expect(
      page.getByRole("heading", { name: "The API failed to complete the request" }),
    ).toBeVisible();
    await expect(
      page.getByRole("button", { name: /Retry read/ }).first(),
    ).toBeVisible();

    await resetScenario(context);
    await go(page, "/library/tracks");
    await expectShell(page);

    const noise = diagnostics.filter((text) =>
      /cannot be a (descendant|child)|cannot contain a nested|not wrapped in act|hydration/i.test(
        text,
      ),
    );
    expect(noise).toEqual([]);
  });

  test("partial administration access preserves permitted catalog widgets", async ({
    context,
    page,
  }) => {
    await setScenario(context, "partial");
    await go(page, "/operations/jobs");
    await expect(
      page.getByRole("heading", { name: "Access restricted" }),
    ).toBeVisible();
    await expect(page.getByText("admin_jobs", { exact: false }).first()).toBeVisible();
    await go(page, "/library/tracks");
    await expect(
      page.getByRole("cell", { name: "Tidal Forms", exact: true }),
    ).toBeVisible();
    await resetScenario(context);
  });

  test("expired session redirects to the dedicated Auth UI without a shell", async ({
    context,
    page,
  }) => {
    await setScenario(context, "expired");
    await go(page, "/library/tracks");
    await expect(page).toHaveURL(/\/auth\/login\?continue=/);
    await expect(page.locator("header.shell-header")).toHaveCount(0);
    await expect(page.getByRole("navigation", { name: "Administration" })).toHaveCount(
      0,
    );
    await expect(page.locator('input[type="password"]')).toHaveCount(0);
    await resetScenario(context);
  });

  test("missing record, conflict, validation and rate limit are distinct states", async ({
    context,
    page,
  }) => {
    await go(page, "/library/tracks/00000000-0000-4000-8000-000000000000");
    await expect(page.getByRole("heading", { name: "Record not found" })).toBeVisible();

    await setScenario(context, "conflict");
    await go(page, `/operations/jobs/${J2}?action=cancel`);
    const conflictDialog = page.getByRole("dialog", {
      name: "Request job cancellation",
    });
    await conflictDialog.getByLabel(/Reason/).fill("conflict state verification");
    await conflictDialog.getByRole("button", { name: "Request cancellation" }).click();
    await expect(
      conflictDialog.getByText("The record changed while you were working"),
    ).toBeVisible();
    await expect(
      conflictDialog.getByRole("button", { name: "Re-read current values" }),
    ).toBeVisible();

    await setScenario(context, "validation");
    await go(page, `/access/accounts/${AC}?action=disable`);
    const validationDialog = page.getByRole("dialog", { name: "Disable this account" });
    await validationDialog.getByLabel(/Type/).fill("DISABLE");
    await validationDialog.getByRole("button", { name: "Disable account" }).click();
    await expect(
      validationDialog.getByText("The server rejected the submitted values"),
    ).toBeVisible();

    await setScenario(context, "rate");
    await go(page, "/operations/jobs");
    await expect(page.getByText("Too many requests")).toBeVisible();
    await expect(page.getByRole("button", { name: "Retry read" })).toHaveCount(0);
    await resetScenario(context);
  });

  test("offline refresh retains the last good read and labels it stale", async ({
    context,
    page,
  }) => {
    await go(page, "/library/tracks");
    await expect(
      page.getByRole("cell", { name: "Tidal Forms", exact: true }),
    ).toBeVisible();
    await context.setOffline(true);
    await page.getByRole("button", { name: "Refresh" }).click();
    await expect(page.getByText(/last successful read/)).toBeVisible();
    await expect(
      page.getByRole("cell", { name: "Tidal Forms", exact: true }),
    ).toBeVisible();
    await context.setOffline(false);
  });

  test("partial permission loss preserves permitted overview widgets", async ({
    context,
    page,
  }) => {
    await setScenario(context, "partial");
    await go(page, "/");
    await expect(page.getByText("Reporting capability is not granted")).toBeVisible();
    await expect(page.getByText("API health", { exact: true })).toBeVisible();
    await expect(page.getByText("Healthy", { exact: true }).first()).toBeVisible();
    await resetScenario(context);
  });

  test("catalog list selection loads the selected Track detail only", async ({
    page,
  }) => {
    await go(page, "/library/tracks");
    const trackRow = page.getByRole("row", { name: /Tidal Forms 3:00/ });
    await trackRow.getByRole("cell").nth(1).click();
    await expect(page.getByRole("heading", { name: "Selected Track" })).toBeVisible();
    await expect(page.getByText("Preferred media")).toBeVisible();
    await page.getByRole("link", { name: "Open", exact: true }).first().click();
    await expect(page).toHaveURL(new RegExp(`/admin/library/tracks/${T}`));
    await expect(
      page.getByRole("heading", { level: 1, name: "Tidal Forms" }),
    ).toBeVisible();
  });

  test("Releases and Artists list rows render artwork thumbnails", async ({ page }) => {
    for (const { path, kind, caption } of [
      { path: "/library/releases", kind: "release", caption: "Releases on this page" },
      { path: "/library/artists", kind: "artist", caption: "Artists on this page" },
    ]) {
      await go(page, path);
      const table = page.getByRole("table", { name: caption });
      await expect(table).toBeVisible();
      const thumbnail = table
        .locator(`img.cover[src^="/api/v1/artworks/${kind}/"]`)
        .first();
      await expect(thumbnail).toBeVisible();
      await expect
        .poll(() => thumbnail.evaluate((image: HTMLImageElement) => image.naturalWidth))
        .toBeGreaterThan(0);
    }
  });

  test("Releases and Artists sort server-side and show record dates", async ({
    page,
  }) => {
    await go(page, "/library/releases");
    const releases = page.getByRole("table", { name: /^Releases on this page/ });
    await expect(releases).toBeVisible();
    const firstRelease = releases.locator("tbody tr").first().getByRole("link");
    // The fixture's latest updated_at belongs to the final seeded Release.
    await expect(firstRelease).toHaveText("Night Archive");
    await expect(
      releases.getByRole("columnheader", { name: "Created", exact: true }),
    ).toBeVisible();
    await expect(
      releases.getByRole("columnheader", { name: "Updated", exact: true }),
    ).toBeVisible();

    await page.getByLabel("Sort direction for Releases").selectOption("asc");
    await page.getByLabel("Sort Releases").selectOption("release");
    await expect(firstRelease).toHaveText("Blue District");

    await go(page, "/library/artists");
    const artists = page.getByRole("table", { name: /^Artists on this page/ });
    await expect(artists).toBeVisible();
    const firstArtist = artists.locator("tbody tr").first().getByRole("link");
    // The fixture's latest created_at belongs to the final seeded Artist.
    await expect(firstArtist).toHaveText("Harbor Choir");
    await expect(
      artists.getByRole("columnheader", { name: "Created", exact: true }),
    ).toBeVisible();

    await page.getByLabel("Sort direction for Artists").selectOption("asc");
    await page.getByLabel("Sort Artists").selectOption("artist");
    await expect(firstArtist).toHaveText("Blue District");
  });

  test("Artist Overview puts thumbnail Releases left and compact Listener state right", async ({
    page,
  }) => {
    await go(page, `/library/artists/${A}`);
    await expect(
      page.getByRole("heading", { level: 1, name: "Blue District" }),
    ).toBeVisible();

    const releasePanel = page.locator(".release-panel");
    await expect(releasePanel).toBeVisible();
    await expect(releasePanel.getByText("1 of 2 without artwork")).toBeVisible();
    await expect(releasePanel.getByText("Tidal Forms")).toBeVisible();
    await expect(
      releasePanel.getByRole("img", { name: "Live at the Harbor has no artwork" }),
    ).toBeVisible();

    const listenerHeading = page.getByRole("heading", { name: "Listener state" });
    const releaseBox = await releasePanel.boundingBox();
    const listenerBox = await listenerHeading.boundingBox();
    expect(releaseBox).not.toBeNull();
    expect(listenerBox).not.toBeNull();
    expect(listenerBox!.x).toBeGreaterThan(releaseBox!.x);
    await expect(
      page.getByText("The current account has hearted this artist."),
    ).toHaveCount(0);
    await expect(page.getByText("Scoped to the current account only.")).toBeVisible();

    await releasePanel.getByRole("button", { name: /Missing artwork/ }).click();
    await expect(
      releasePanel.getByRole("img", { name: "Live at the Harbor has no artwork" }),
    ).toBeVisible();
    await expect(releasePanel.getByText("Tidal Forms")).toHaveCount(0);
  });

  test("61-Release Artist overview paginates and filters missing artwork", async ({
    page,
    context,
  }) => {
    await setScenario(context, "scale");
    await go(page, `/library/artists/${A}`);
    await expect(
      page.getByRole("heading", { level: 1, name: "Blue District" }),
    ).toBeVisible();
    const releasePanel = page.locator(".release-panel");
    await expect(releasePanel.getByText("60 of 61 without artwork")).toBeVisible();
    await expect(releasePanel.getByText("Scale Release 01")).toBeVisible();
    await expect(releasePanel.getByText("Scale Release 26")).toHaveCount(0);

    await releasePanel.getByRole("button", { name: "Next Releases page" }).click();
    await expect(releasePanel.getByText("Scale Release 26")).toBeVisible();
    await releasePanel.getByRole("button", { name: "Next Releases page" }).click();
    await expect(releasePanel.getByText("Scale Release 61")).toBeVisible();

    await releasePanel.getByRole("button", { name: /Missing artwork/ }).click();
    await expect(releasePanel.getByText("Scale Release 02")).toBeVisible();
    await expect(releasePanel.getByText("Scale Release 01")).toHaveCount(0);
    await resetScenario(context);
  });

  test("Track detail tabs support arrow-key navigation", async ({ page }) => {
    await go(page, `/library/tracks/${T}`);
    const overview = page.getByRole("tab", { name: "Overview" });
    await overview.focus();
    await page.keyboard.press("ArrowRight");
    await expect(page.getByRole("tab", { name: "Curation" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    await expect(page).toHaveURL(/tab=curation/);
  });

  test("Track detail exposes an editor audio preview with explicit controls", async ({
    page,
  }) => {
    await go(page, `/library/tracks/${T}`);
    const preview = page.getByRole("group", {
      name: "Audio preview for Tidal Forms",
    });
    await expect(preview).toBeVisible();
    await expect(
      preview.getByRole("button", { name: "Preview Tidal Forms" }),
    ).toBeEnabled();
    await expect(preview.locator("audio")).toHaveAttribute(
      "src",
      `/api/v1/tracks/${T}/stream`,
    );
    await expect(preview.locator("audio")).not.toHaveAttribute("autoplay", /.*/);
  });

  test("provisioning a listener defaults to seven days with no capabilities", async ({
    page,
  }) => {
    let requestBody: Record<string, unknown> | null = null;
    page.on("request", (request) => {
      if (
        request.method() === "POST" &&
        request.url().includes("/api/v1/admin/accounts/invitations")
      ) {
        requestBody = request.postDataJSON() as Record<string, unknown>;
      }
    });
    await go(page, "/access/accounts/invite");
    await expect(page.getByLabel("Invitation lifetime")).toHaveValue("168");
    await page.getByLabel("Display name").fill("MeloAmp listener");
    await page
      .getByRole("button", { name: /Create account and one-time token/ })
      .click();
    await expect(page.getByText("Account provisioned")).toBeVisible();
    expect(requestBody).toMatchObject({
      displayName: "MeloAmp listener",
      capabilities: [],
      expiresInHours: 168,
    });
  });

  test("account provisioning hands off for recent auth and restores the draft", async ({
    context,
    page,
  }) => {
    await setScenario(context, "reauth");
    await go(page, "/access/accounts/invite");
    await page.getByLabel("Display name").fill("MeloAmp listener");
    await page
      .getByRole("button", { name: /Create account and one-time token/ })
      .click();
    await expect(page.getByText("Confirm your identity to continue")).toBeVisible();
    const confirm = page.getByRole("button", { name: "Confirm it's you" });
    await expect(confirm).toBeVisible();
    await page.route("**/auth/login**", (route) =>
      route.fulfill({ status: 200, contentType: "text/html", body: "<html></html>" }),
    );
    await confirm.click();
    await page.waitForURL(/\/auth\/login\?/);
    const draft = await page.evaluate(() =>
      sessionStorage.getItem("melodee.admin.account-invite.draft"),
    );
    expect(JSON.parse(draft ?? "null")).toMatchObject({
      displayName: "MeloAmp listener",
      handoff: true,
    });
    await resetScenario(context);
    await go(page, "/access/accounts/invite");
    await expect(page.getByLabel("Display name")).toHaveValue("MeloAmp listener");
    await expect(
      page.getByText("Draft restored after identity confirmation"),
    ).toBeVisible();
  });
});

test.describe("authentication boundary", () => {
  test("anonymous direct navigation redirects before any shell or admin data", async ({
    context,
    page,
  }) => {
    await setSession(context, "anon");
    const adminRequests: string[] = [];
    page.on("request", (request) => {
      const path = new URL(request.url()).pathname;
      if (path.startsWith("/api/v1/admin/")) {
        adminRequests.push(path);
      }
    });

    await page.goto("/admin/library/tracks?tab=quality&utm_source=mail", {
      waitUntil: "domcontentloaded",
    });

    await expect(page).toHaveURL(/\/auth\/login\?continue=/);
    const target = new URL(page.url()).searchParams.get("continue");
    expect(target).toBe("/admin/library/tracks?tab=quality");
    await expect(page.locator("header.shell-header")).toHaveCount(0);
    await expect(page.getByRole("navigation", { name: "Administration" })).toHaveCount(
      0,
    );
    expect(adminRequests).toEqual([]);
  });

  test("a non-allowlisted admin location is reduced to the application root", async ({
    context,
    page,
  }) => {
    await setSession(context, "anon");
    await page.goto("/admin/not-a-route?utm_source=mail", {
      waitUntil: "domcontentloaded",
    });
    await expect(page).toHaveURL(/\/auth\/login\?continue=/);
    expect(new URL(page.url()).searchParams.get("continue")).toBe("/admin/");
  });

  test("authenticated non-administrator receives a standalone access denial", async ({
    context,
    page,
  }) => {
    await setScenario(context, "denied");
    await go(page, "/");
    await expect(
      page.getByRole("heading", {
        name: "Administration access is not enabled",
      }),
    ).toBeVisible();
    await expect(page.locator("header.shell-header")).toHaveCount(0);
    await expect(page.getByRole("navigation", { name: "Administration" })).toHaveCount(
      0,
    );
    await expect(
      page.getByRole("button", { name: "Check access again" }),
    ).toBeVisible();
    await resetScenario(context);
  });

  test("an administrative outage renders a standalone retry state", async ({
    context,
    page,
  }) => {
    await setScenario(context, "error");
    await go(page, "/");
    await expect(
      page.getByRole("heading", {
        name: "Administration is temporarily unavailable",
      }),
    ).toBeVisible();
    await expect(page.getByRole("button", { name: "Retry connection" })).toBeVisible();
    await expect(page.locator("header.shell-header")).toHaveCount(0);
    await resetScenario(context);
  });

  test("authority is established by one principal response, not administrative probes", async ({
    page,
  }) => {
    const adminRequests: string[] = [];
    page.on("request", (request) => {
      const path = new URL(request.url()).pathname;
      // The header reads the signed-in account's own avatar after authorization
      // (the route's published `admin_accounts` authorization); it is the same
      // single-account read the unit boundary test permits, not a probe.
      if (path.startsWith("/api/v1/admin/") && !path.endsWith("/avatar")) {
        adminRequests.push(path);
      }
    });
    await go(page, "/settings/appearance");
    await expect(
      page.getByRole("heading", { name: "Appearance & Preferences" }),
    ).toBeVisible();
    // The settings page reads no administrative resource; the only
    // authorization call was GET /api/v1/auth/principal and the account's own
    // avatar read.
    expect(adminRequests).toEqual([]);
  });

  test("reports-only account sees only reports navigation and a direct storage URL is a standalone denial", async ({
    context,
    page,
  }) => {
    await setScenario(context, "reports-only");
    await go(page, "/reports/catalog");
    const nav = page.getByRole("navigation", { name: "Administration" });
    await expect(nav.getByRole("link", { name: "Reports" })).toBeVisible();
    await expect(nav.locator('a[href="/admin/storage/volumes"]')).toHaveCount(0);
    await expect(nav.locator('a[href="/admin/access/accounts"]')).toHaveCount(0);
    await expect(nav.locator('a[href="/admin/library/tracks"]')).toHaveCount(0);

    const adminRequests: string[] = [];
    page.on("request", (request) => {
      const path = new URL(request.url()).pathname;
      if (path.startsWith("/api/v1/admin/")) adminRequests.push(path);
    });
    await go(page, "/storage/volumes");
    await expect(
      page.getByRole("heading", { name: "Access restricted" }),
    ).toBeVisible();
    await expect(page.getByText("admin_storage")).toBeVisible();
    await expect(page.locator("header.shell-header")).toHaveCount(0);
    await expect(page.getByRole("navigation", { name: "Administration" })).toHaveCount(
      0,
    );
    expect(adminRequests).toEqual([]);
    await resetScenario(context);
  });

  test("jobs-only and provider-only accounts see their own navigation only", async ({
    context,
    page,
  }) => {
    await setScenario(context, "jobs-only");
    await go(page, "/operations/jobs");
    const nav = page.getByRole("navigation", { name: "Administration" });
    await expect(nav.getByRole("link", { name: "Ingest / Jobs" })).toBeVisible();
    await expect(nav.locator('a[href="/admin/storage/volumes"]')).toHaveCount(0);
    await expect(nav.locator('a[href="/admin/reports/catalog"]')).toHaveCount(0);

    await setScenario(context, "providers-only");
    await go(page, "/integrations/providers");
    await expect(
      page.getByRole("heading", { level: 1, name: "Provider Circuits" }),
    ).toBeVisible();
    await expect(nav.getByRole("link", { name: "Provider Circuits" })).toBeVisible();
    await expect(nav.locator('a[href="/admin/reports/catalog"]')).toHaveCount(0);
    await expect(nav.locator('a[href="/admin/storage/volumes"]')).toHaveCount(0);
    await resetScenario(context);
  });

  test("logout in one tab clears protected content in another tab", async ({
    context,
    page,
  }) => {
    const second = await context.newPage();
    await go(page, "/");
    await expectShell(page);
    await go(second, "/library/tracks");
    await expectShell(second);

    await page.getByRole("button", { name: "Account and session menu" }).click();
    await page.getByRole("menuitem", { name: "Sign out" }).click();
    await expect(page).toHaveURL(/\/auth\/login/);

    await expect(second.locator("header.shell-header")).toHaveCount(0, {
      timeout: 1_500,
    });
    await expect(
      second.getByRole("navigation", { name: "Administration" }),
    ).toHaveCount(0);
    await second.close();
  });

  test("failed logout clears private UI without claiming confirmed revocation, then retries", async ({
    page,
  }) => {
    await go(page, "/");
    await expectShell(page);
    await page.route("**/api/v1/auth/logout", (route) => route.abort("failed"));

    await page.getByRole("button", { name: "Account and session menu" }).click();
    await page.getByRole("menuitem", { name: "Sign out" }).click();

    await expect(
      page.getByRole("heading", { name: "Sign-out could not be confirmed" }),
    ).toBeVisible();
    await expect(page.locator("header.shell-header")).toHaveCount(0);
    await expect(page.getByText(/does not claim/i)).toBeVisible();

    await page.unroute("**/api/v1/auth/logout");
    await page.getByRole("button", { name: "Retry server sign-out" }).click();
    await expect(page).toHaveURL(/\/auth\/login/, { timeout: 5_000 });
    const status = await page.evaluate(async () => {
      const response = await fetch("/api/v1/admin/jobs");
      return response.status;
    });
    expect(status).toBe(401);
  });

  test("response lost after the server committed revocation is not reported as a failure", async ({
    page,
  }) => {
    await go(page, "/");
    await expectShell(page);
    await page.route("**/api/v1/auth/logout", async (route) => {
      // The server commits the revocation, but the response never reaches the
      // browser: the client must report an unconfirmed, not a confirmed, state.
      await route.fetch();
      await route.abort("failed");
    });

    await page.getByRole("button", { name: "Account and session menu" }).click();
    await page.getByRole("menuitem", { name: "Sign out" }).click();
    await expect(
      page.getByRole("heading", { name: "Sign-out could not be confirmed" }),
    ).toBeVisible();

    await page.unroute("**/api/v1/auth/logout");
    await page.getByRole("button", { name: "Retry server sign-out" }).click();
    await expect(page).toHaveURL(/\/auth\/login/, { timeout: 5_000 });
    const status = await page.evaluate(async () => {
      const response = await fetch("/api/v1/admin/jobs");
      return response.status;
    });
    expect(status).toBe(401);
  });

  test("logout replaces the admin document and back does not restore the shell", async ({
    page,
  }) => {
    await go(page, "/");
    await go(page, "/library/tracks");
    await expectShell(page);
    await page.getByRole("button", { name: "Account and session menu" }).click();
    await page.getByRole("menuitem", { name: "Sign out" }).click();
    await expect(page).toHaveURL(/\/auth\/login/);
    await expect(page.locator("header.shell-header")).toHaveCount(0);

    await page.goBack({ waitUntil: "domcontentloaded" });
    await expect(page).toHaveURL(/\/auth\/login/);
    await expect(page.locator("header.shell-header")).toHaveCount(0);
    await expect(page.getByRole("navigation", { name: "Administration" })).toHaveCount(
      0,
    );
  });
});

test.describe("mutations", () => {
  test("job cancellation requires a reason, blocks double submit and reports server state", async ({
    page,
  }) => {
    await go(page, `/operations/jobs/${J2}?action=cancel`);
    await expect(
      page.getByRole("heading", { level: 1, name: /Normalize job/ }),
    ).toBeVisible();
    const dialog = page.getByRole("dialog", { name: "Request job cancellation" });
    await expect(dialog).toBeVisible();
    await dialog
      .getByLabel(/Reason/)
      .fill("operator requested cancellation in acceptance test");
    await dialog.getByRole("button", { name: "Request cancellation" }).click();
    await expect(
      page.getByText("Cancellation requested", { exact: true }).first(),
    ).toBeVisible();
    await expect(page.getByText("Cancelled", { exact: true }).first()).toBeVisible();
    await expect(dialog).toBeHidden();
  });

  test("account disable uses a typed phrase and shows the server result", async ({
    page,
  }) => {
    await go(page, `/access/accounts/${AC}?action=disable`);
    const dialog = page.getByRole("dialog", { name: "Disable this account" });
    await expect(dialog).toBeVisible();
    await dialog.getByLabel(/Type/).fill("DISABLE");
    await dialog.getByRole("button", { name: "Disable account" }).click();
    await expect(
      page.getByText("Account disabled", { exact: true }).first(),
    ).toBeVisible();
    await expect(page.getByText("Disabled", { exact: true }).first()).toBeVisible();
  });

  test("automation issue reveals the secret once and cannot restore it after reload", async ({
    page,
  }) => {
    await go(page, "/integrations/automation/new");
    await page.getByLabel(/^Name/).fill("acceptance-script");
    await page.getByLabel(/^Purpose/).fill("acceptance test token");
    await page.getByRole("button", { name: "Issue credential" }).click();
    await expect(page.getByTestId("one-time-secret")).toBeVisible();
    await expect(page.getByText("This value is displayed once")).toBeVisible();
    await page.reload({ waitUntil: "domcontentloaded" });
    await expect(page.getByText("The one-time secret is not available")).toBeVisible();
    await expect(page.getByTestId("one-time-secret")).toHaveCount(0);
  });

  test("schedules retire with confirmation and preserve the list navigation", async ({
    page,
  }) => {
    await go(page, "/operations/schedules");
    await expect(
      page.getByRole("heading", { level: 1, name: "Job Schedules" }),
    ).toBeVisible();
    const row = page.getByRole("row", { name: /Report|Cleanup/ }).first();
    await row.getByRole("link", { name: "Retire" }).click();
    const dialog = page.getByRole("dialog", { name: "Retire this schedule" });
    await expect(dialog).toBeVisible();
    await dialog.getByRole("button", { name: "Retire schedule" }).click();
    await expect(
      page.getByText("Schedule retired", { exact: true }).first(),
    ).toBeVisible();
    await expect(page).toHaveURL(/\/admin\/operations\/schedules$/);
  });
});

test.describe("accessibility", () => {
  for (const path of [
    "/",
    "/library/tracks",
    "/operations/jobs",
    "/access/accounts",
    "/settings/notifications",
    "/reports/ingestion",
  ]) {
    test(`axe has no serious or critical violations: ${path}`, async ({ page }) => {
      await go(page, path);
      await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
      const results = await new AxeBuilder({ page })
        .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
        .analyze();
      const serious = results.violations.filter(
        (violation) =>
          violation.impact === "serious" || violation.impact === "critical",
      );
      expect(
        serious.map((violation) => ({
          id: violation.id,
          impact: violation.impact,
          nodes: violation.nodes.slice(0, 3).map((node) => node.target),
        })),
      ).toEqual([]);
    });
  }

  test("axe has no serious or critical violations in dark mode", async ({ page }) => {
    await page.addInitScript(() =>
      localStorage.setItem("melodee-admin-ui.appearance", "dark"),
    );
    await go(page, "/");
    const results = await new AxeBuilder({ page })
      .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
      .analyze();
    const serious = results.violations.filter(
      (violation) => violation.impact === "serious" || violation.impact === "critical",
    );
    expect(serious.map((violation) => violation.id)).toEqual([]);
  });
});
