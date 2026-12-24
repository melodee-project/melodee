import { chromium } from "@playwright/test";

const base = process.env.ADMIN_BASE ?? "http://localhost:5173/admin";
const T = "cdab8924-0000-4000-8000-000000000100";
const A = "9b571248-0000-4000-8000-000000000200";
const R = "69029b6c-0000-4000-8000-000000000300";
const V = "36ae2490-0000-4000-8000-000000000400";
const AS = "0459adb4-0000-4000-8000-000000000500";
const J = "d20536d8-0000-4000-8000-000000000600";
const RV = "6d5c4920-0000-4000-8000-000000000800";
const AC = "3b07d244-0000-4000-8000-000000000900";
const TK = "500857c0-0000-4000-8000-000000000960";
const SN = "ac5dd994-0000-4000-8000-000000000980";

const routes = [
  ["/", "Dashboard Overview"],
  ["/search?q=tidal", "Search"],
  ["/library/tracks", "Library · Tracks"],
  [`/library/tracks/${T}`, "Tidal Forms"],
  [`/library/tracks/${T}/quality`, "Track Quality"],
  ["/library/artists", "Library · Artists"],
  ["/library/artist-merges", "Artist merges"],
  [`/library/artists/${A}`, "Artist detail"],
  ["/library/curations", "Curations"],
  ["/library/curations/d65ee48c-0000-4000-8000-000000001100", "Test Curation"],
  ["/library/curations/import", "Import a Curation"],
  ["/library/curations/sources", "Curation sources"],
  ["/library/curations/reviews", "Missing & Wanted"],
  [
    "/library/curations/references/a40a6db0-0000-4000-8000-000000001200",
    "Test Artist — Test Release",
  ],
  ["/library/releases", "Library · Releases"],
  ["/library/releases/virtual", "Library · Virtual Releases"],
  [`/library/releases/${R}`, "Release detail"],
  ["/corrections/reviews", "Catalog Corrections"],
  [`/corrections/reviews/${RV}`, "Review detail"],
  [`/corrections/locks/track/${T}`, "Metadata & asset locks"],
  ["/corrections/merge", "Merge canonical Tracks"],
  [`/corrections/merge?source=${T}`, "Merge canonical Tracks"],
  [
    `/corrections/split?mergeId=${"f19dfaf3-0000-4000-8000-000000000995"}`,
    "Reverse a Track merge",
  ],
  ["/corrections/transfer", "Correction Import / Export"],
  ["/library/artwork/track/" + T, "Artwork Management"],
  ["/library/artwork/maintenance", "Artwork Maintenance"],
  ["/ingest/inbound", "Inbound Storage Browser"],
  ["/ingest/new", "Queue Inbound Ingestion"],
  ["/ingest/normalize", "Queue Audio Normalization"],
  ["/operations/jobs", "Ingest Operations"],
  [`/operations/jobs/${J}`, "Job detail"],
  [`/operations/jobs/${J}?action=cancel`, "Job detail"],
  ["/operations/job-controls", "Job Controls"],
  ["/operations/schedules", "Job Schedules"],
  ["/operations/schedules/new", "New schedule"],
  ["/operations/schedules/9fb0bffc-0000-4000-8000-000000000700", "Edit schedule"],
  ["/storage/volumes", "Storage Locations"],
  [`/storage/volumes/${V}`, "Volume · music-primary"],
  ["/storage/assets", "Storage Assets"],
  [`/storage/assets/${AS}`, "Storage asset"],
  [`/storage/assets/${AS}?action=move`, "Storage asset"],
  [`/storage/assets/${AS}?action=quarantine`, "Storage asset"],
  ["/reports/acclaim", "Acclaim"],
  ["/reports/curations", "Curation reports"],
  ["/reports/catalog", "Reports · Catalog"],
  ["/reports/releases/missing-artwork", "Reports · Releases without artwork"],
  ["/reports/artists/missing-artwork", "Reports · Artists without artwork"],
  ["/reports/storage", "Reports · Storage"],
  ["/reports/providers", "Reports · Providers"],
  ["/reports/jobs", "Reports · Jobs"],
  ["/reports/quality", "Reports · Quality / MQS"],
  ["/reports/ingestion", "Reports · Ingestion"],
  ["/reports/snapshots", "Reports · Snapshots"],
  [`/reports/snapshots/${SN}`, "Report snapshot"],
  ["/access/accounts", "Users & Access"],
  [`/access/accounts/${AC}`, "Library administrator"],
  [`/access/accounts/${AC}?action=disable`, "Library administrator"],
  ["/access/devices", "Devices & Sessions"],
  ["/access/compatibility", "Compatibility Credentials"],
  ["/integrations/automation", "Automation Credentials"],
  ["/integrations/automation/new", "Issue Automation Credential"],
  [`/integrations/credentials/${TK}`, "Revoke credential"],
  ["/integrations/providers", "Provider Circuits"],
  ["/system/notifications", "Notification Deliveries"],
  ["/system/notifications?action=test", "Notification Deliveries"],
  ["/settings/notifications", "Notification Preferences"],
  ["/system/legacy", "Legacy Migration Preview"],
  ["/system/legacy/reconcile", "Legacy Reconciliation"],
  ["/system/status", "System Status"],
  ["/system/configuration", "Configuration"],
  ["/system/doctor", "System Doctor"],
  ["/settings/appearance", "Appearance & Preferences"],
  ["/does-not-exist", "Page not found"],
];

const browser = await chromium.launch();
const context = await browser.newContext({ viewport: { width: 1440, height: 1080 } });
const page = await context.newPage();
let failures = 0;
for (const [route, expected] of routes) {
  const errors = [];
  const bad = [];
  page.removeAllListeners("console");
  page.removeAllListeners("pageerror");
  page.removeAllListeners("response");
  page.on("console", (msg) => {
    if (msg.type() === "error") errors.push(msg.text());
  });
  page.on("pageerror", (err) => errors.push(`pageerror: ${err.message}`));
  page.on("response", (res) => {
    if (res.status() >= 400 && !res.url().includes("favicon"))
      bad.push(`${res.status()} ${new URL(res.url()).pathname}`);
  });
  try {
    await page.goto(`${base}${route}`, { waitUntil: "networkidle", timeout: 20000 });
    await page.waitForTimeout(400);
    const h1 = await page
      .locator("h1")
      .first()
      .textContent({ timeout: 3000 })
      .catch(() => null);
    const body = await page.locator("body").innerText();
    const ok = h1 && body.length > 40 && !body.includes("Unexpected application error");
    if (!ok || errors.length) {
      failures += 1;
      console.log(
        `FAIL ${route}\n  h1=${JSON.stringify(h1)} expected=${JSON.stringify(expected)}\n  errors=${JSON.stringify(errors.slice(0, 3))}\n  http=${JSON.stringify(bad.slice(0, 5))}`,
      );
    } else {
      console.log(`ok   ${route}  → ${h1}`);
    }
  } catch (error) {
    failures += 1;
    console.log(`FAIL ${route} navigation: ${error.message}`);
  }
}
console.log(`\n${failures} failing route(s) of ${routes.length}`);
await browser.close();
process.exit(failures === 0 ? 0 : 1);
