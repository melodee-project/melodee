import { useMemo, useState, type FormEvent } from "react";
import { useSearchParams } from "react-router";
import { Checkbox, NumberInput, Select, TextInput } from "@mantine/core";
import {
  IconAlertTriangle,
  IconAward,
  IconBookmark,
  IconChartBar,
  IconCircleCheck,
  IconDisc,
  IconDownload,
  IconHelpCircle,
  IconTrash,
  IconTrophy,
} from "@tabler/icons-react";
import {
  createAdminCurationView,
  deleteAdminCurationView,
  getAdminCurationAppearances,
  getAdminCurationByArtist,
  getAdminCurationCompletion,
  getAdminCurationDecadeGenre,
  getAdminCurationMissingArtists,
  getAdminCurationOverview,
  getAdminCurationOverlap,
  getAdminCurationProgress,
  getAdminCurationSourcesReport,
  listAdminCurationViews,
  planAdminCurationAcquisitions,
} from "../../api/endpoints";
import type {
  CurationAcquisitionPlan,
  CurationAppearanceRow,
  CurationByArtistRow,
  CurationCompletionRow,
  CurationDecadeGenreRow,
  CurationMissingArtistRow,
  CurationOverlapRow,
  CurationProgressReport,
  CurationSavedView,
  CurationSourceRow,
} from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { usePageTitle } from "../../shared/usePageTitle";
import { downloadCsv } from "../../shared/download";
import { PageHeader, Panel, StatusPill } from "../../design-system/layout";
import { MetricGrid } from "../../design-system/MetricGrid";
import { AsyncBoundary, MutationError } from "../../design-system/AsyncBoundary";
import { Button } from "../../design-system/Button";
import {
  DataTable,
  type Column,
  type SortDirection,
} from "../../design-system/DataTable";
import { formatAcclaim, formatAcclaimMicros } from "../curations/curationFormat";

type ReportKey =
  | "overview"
  | "completion"
  | "appearances"
  | "overlap"
  | "byArtist"
  | "missingArtists"
  | "decadeGenre"
  | "sources"
  | "progress"
  | "planner";

const REPORTS: ReadonlyArray<{ key: ReportKey; label: string }> = [
  { key: "overview", label: "Overview" },
  { key: "completion", label: "Completion" },
  { key: "appearances", label: "Appearances" },
  { key: "overlap", label: "Overlap" },
  { key: "byArtist", label: "By Artist" },
  { key: "missingArtists", label: "Missing Artists" },
  { key: "decadeGenre", label: "Decade & genre" },
  { key: "sources", label: "Sources" },
  { key: "progress", label: "Progress" },
  { key: "planner", label: "Planner" },
];

const STRATEGIES = [
  { value: "highest-acclaim", label: "Highest Acclaim" },
  { value: "most-covered-curations", label: "Most covered Curations" },
  { value: "most-completions", label: "Most completions" },
  { value: "smallest-gaps", label: "Smallest gaps" },
  { value: "new-artists", label: "New Artists" },
  { value: "existing-artist-discographies", label: "Existing Artist discographies" },
  { value: "wanted-first", label: "Wanted first" },
];

function OverviewReport() {
  const report = useApiResource(
    (signal) => getAdminCurationOverview(signal),
    "curation-overview",
  );
  const data = report.data;
  return (
    <AsyncBoundary
      status={report.status}
      error={report.error}
      data={data}
      onRetry={report.reload}
      forbiddenCapability="admin_reports"
      loadingLabel="Loading overview"
    >
      {data ? (
        <MetricGrid
          metrics={[
            {
              label: "Active Curations",
              value: String(data.activeCurations),
              note: "Current lifecycle",
              tone: "info",
              icon: <IconAward size={18} />,
            },
            {
              label: "Recognized Releases",
              value: String(data.distinctReleases),
              note: "Confirmed targets",
              icon: <IconDisc size={18} />,
            },
            {
              label: "Fully satisfied",
              value: String(data.fullySatisfied),
              note: "All requirements available",
              tone: "success",
              icon: <IconCircleCheck size={18} />,
            },
            {
              label: "Outstanding",
              value: String(data.outstanding),
              note: "At least one gap",
              tone: data.outstanding > 0 ? "warning" : "neutral",
              icon: <IconAlertTriangle size={18} />,
            },
            {
              label: "Pending identities",
              value: String(data.pendingIdentities),
              note: "Needs match review",
              tone: data.pendingIdentities > 0 ? "warning" : "neutral",
              icon: <IconHelpCircle size={18} />,
            },
            {
              label: "Completed Curations",
              value: String(data.completedCurations),
              note: "No eligible gap",
              tone: data.completedCurations > 0 ? "success" : "neutral",
              icon: <IconTrophy size={18} />,
            },
            {
              label: "Wanted",
              value: String(data.wanted),
              note: "Unfulfilled preference",
              tone: data.wanted > 0 ? "info" : "neutral",
              icon: <IconBookmark size={18} />,
            },
          ]}
        />
      ) : null}
    </AsyncBoundary>
  );
}

function CompletionReport() {
  const report = useApiResource(
    (signal) => getAdminCurationCompletion(signal),
    "curation-completion",
  );
  const columns: ReadonlyArray<Column<CurationCompletionRow>> = [
    { key: "title", header: "Curation", render: (row) => <strong>{row.title}</strong> },
    { key: "source", header: "Source", render: (row) => row.sourceName },
    { key: "targets", header: "Targets", numeric: true, render: (row) => row.targets },
    {
      key: "available",
      header: "Available",
      numeric: true,
      render: (row) => row.inLibrary,
    },
    { key: "partial", header: "Partial", numeric: true, render: (row) => row.partial },
    { key: "missing", header: "Missing", numeric: true, render: (row) => row.missing },
    { key: "ignored", header: "Ignored", numeric: true, render: (row) => row.ignored },
    {
      key: "actual",
      header: "Actual",
      numeric: true,
      render: (row) => (row.actualPercent === null ? "—" : `${row.actualPercent}%`),
    },
    {
      key: "adjusted",
      header: "Adjusted",
      numeric: true,
      render: (row) => (row.adjustedPercent === null ? "—" : `${row.adjustedPercent}%`),
    },
  ];
  return (
    <AsyncBoundary
      status={report.status}
      error={report.error}
      data={report.data}
      onRetry={report.reload}
      forbiddenCapability="admin_reports"
      loadingLabel="Loading completion"
    >
      {report.data ? (
        <DataTable
          rows={report.data}
          columns={columns}
          rowKey={(row) => row.id}
          caption="Curation completion"
          rowLabel={(row) => row.title}
        />
      ) : null}
    </AsyncBoundary>
  );
}

function AppearancesReport() {
  const report = useApiResource(
    (signal) => getAdminCurationAppearances({ limit: 50 }, signal),
    "curation-appearances",
  );
  const columns: ReadonlyArray<Column<CurationAppearanceRow>> = [
    {
      key: "release",
      header: "Release",
      render: (row) => <strong>{row.title}</strong>,
    },
    { key: "artist", header: "Artist", render: (row) => row.artist },
    {
      key: "count",
      header: "Curations",
      numeric: true,
      render: (row) => row.curationCount,
    },
    {
      key: "publishers",
      header: "Publishers",
      numeric: true,
      render: (row) => row.publisherCount,
    },
    {
      key: "best",
      header: "Best rank",
      numeric: true,
      render: (row) => (row.bestRank ? `#${row.bestRank}` : "—"),
    },
    {
      key: "score",
      header: "Acclaim",
      numeric: true,
      render: (row) => formatAcclaim(row.score),
    },
  ];
  return (
    <AsyncBoundary
      status={report.status}
      error={report.error}
      data={report.data}
      onRetry={report.reload}
      loadingLabel="Loading appearances"
    >
      {report.data ? (
        <DataTable
          rows={report.data}
          columns={columns}
          rowKey={(row) => row.referenceId}
          caption="Most frequently curated Releases"
          rowLabel={(row) => `${row.artist} — ${row.title}`}
        />
      ) : null}
    </AsyncBoundary>
  );
}

function MissingArtistsReport() {
  const report = useApiResource(
    (signal) => getAdminCurationMissingArtists(signal),
    "curation-missing-artists",
  );
  const columns: ReadonlyArray<Column<CurationMissingArtistRow>> = [
    { key: "artist", header: "Artist", render: (row) => <strong>{row.artist}</strong> },
    {
      key: "releases",
      header: "Missing Releases",
      numeric: true,
      render: (row) => row.missingReleases,
    },
    {
      key: "score",
      header: "Best Acclaim",
      numeric: true,
      render: (row) => formatAcclaimMicros(row.bestScoreMicros),
    },
  ];
  return (
    <AsyncBoundary
      status={report.status}
      error={report.error}
      data={report.data}
      onRetry={report.reload}
      loadingLabel="Loading missing Artists"
    >
      {report.data ? (
        <DataTable
          rows={report.data}
          columns={columns}
          rowKey={(row) => row.artist}
          caption="Missing Artists"
          rowLabel={(row) => row.artist}
        />
      ) : null}
    </AsyncBoundary>
  );
}

function ByArtistReport() {
  const report = useApiResource(
    (signal) => getAdminCurationByArtist(signal),
    "curation-by-artist",
  );
  const columns: ReadonlyArray<Column<CurationByArtistRow>> = [
    { key: "artist", header: "Artist", render: (row) => row.artist },
    {
      key: "releases",
      header: "Releases",
      numeric: true,
      render: (row) => row.releases,
    },
    {
      key: "total",
      header: "Total",
      numeric: true,
      render: (row) => formatAcclaimMicros(row.totalScoreMicros),
    },
    {
      key: "mean",
      header: "Mean",
      numeric: true,
      render: (row) => formatAcclaimMicros(row.meanScoreMicros),
    },
    {
      key: "peak",
      header: "Peak",
      numeric: true,
      render: (row) => formatAcclaimMicros(row.peakScoreMicros),
    },
  ];
  return (
    <AsyncBoundary
      status={report.status}
      error={report.error}
      data={report.data}
      onRetry={report.reload}
      loadingLabel="Loading by-Artist report"
    >
      {report.data ? (
        <DataTable
          rows={report.data}
          columns={columns}
          rowKey={(row) => `${row.artistId ?? row.artist}-${row.artist}`}
          caption="Acclaim by Artist"
          rowLabel={(row) => row.artist}
        />
      ) : null}
    </AsyncBoundary>
  );
}

function DecadeGenreReport() {
  const report = useApiResource(
    (signal) => getAdminCurationDecadeGenre(signal),
    "curation-decade-genre",
  );
  const columns: ReadonlyArray<Column<CurationDecadeGenreRow>> = [
    {
      key: "decade",
      header: "Decade",
      render: (row) => (row.decade ? `${row.decade}s` : "Unknown"),
    },
    { key: "genre", header: "Genre", render: (row) => row.genre ?? "Unknown" },
    {
      key: "releases",
      header: "Releases",
      numeric: true,
      render: (row) => row.releases,
    },
    {
      key: "median",
      header: "Median Acclaim",
      numeric: true,
      render: (row) => formatAcclaimMicros(row.medianScoreMicros),
    },
    {
      key: "inLibrary",
      header: "In library",
      numeric: true,
      render: (row) => row.inLibrary,
    },
  ];
  return (
    <AsyncBoundary
      status={report.status}
      error={report.error}
      data={report.data}
      onRetry={report.reload}
      loadingLabel="Loading decade/genre report"
    >
      {report.data ? (
        <DataTable
          rows={report.data}
          columns={columns}
          rowKey={(row) => `${row.decade ?? "unknown"}-${row.genre ?? "unknown"}`}
          caption="Decade and genre distribution"
          rowLabel={(row) => `${row.genre ?? "Unknown"} ${row.decade ?? "unknown"}`}
        />
      ) : null}
    </AsyncBoundary>
  );
}

function OverlapReport() {
  const report = useApiResource(
    (signal) => getAdminCurationOverlap(signal),
    "curation-overlap",
  );
  const columns: ReadonlyArray<Column<CurationOverlapRow>> = [
    { key: "left", header: "Curation", render: (row) => row.leftTitle },
    { key: "right", header: "Compared with", render: (row) => row.rightTitle },
    {
      key: "intersection",
      header: "Shared",
      numeric: true,
      render: (row) => row.intersection,
    },
    { key: "union", header: "Union", numeric: true, render: (row) => row.union },
    {
      key: "jaccard",
      header: "Jaccard",
      numeric: true,
      render: (row) => (row.jaccard == null ? "Undefined" : row.jaccard.toFixed(3)),
    },
  ];
  return (
    <AsyncBoundary
      status={report.status}
      error={report.error}
      data={report.data}
      onRetry={report.reload}
      loadingLabel="Loading overlap"
    >
      {report.data ? (
        <DataTable
          rows={report.data}
          columns={columns}
          rowKey={(row) => `${row.leftId}-${row.rightId}`}
          caption="Curation overlap"
          rowLabel={(row) => `${row.leftTitle} and ${row.rightTitle}`}
        />
      ) : null}
    </AsyncBoundary>
  );
}

function SourcesReport() {
  const report = useApiResource(
    (signal) => getAdminCurationSourcesReport(signal),
    "curation-sources-report",
  );
  const columns: ReadonlyArray<Column<CurationSourceRow>> = [
    {
      key: "source",
      header: "Source",
      render: (row) => <strong>{row.sourceName}</strong>,
    },
    {
      key: "curations",
      header: "Curations",
      numeric: true,
      render: (row) => row.curations,
    },
    {
      key: "memberships",
      header: "Memberships",
      numeric: true,
      render: (row) => row.memberships,
    },
    {
      key: "scored",
      header: "Scored",
      numeric: true,
      render: (row) => row.scoredMemberships,
    },
    { key: "weight", header: "Weight", numeric: true, render: (row) => row.weight },
    {
      key: "score",
      header: "Score share",
      numeric: true,
      render: (row) =>
        row.scoreSharePercent === null ? "—" : `${row.scoreSharePercent}%`,
    },
  ];
  return (
    <AsyncBoundary
      status={report.status}
      error={report.error}
      data={report.data}
      onRetry={report.reload}
      loadingLabel="Loading sources"
    >
      {report.data ? (
        <DataTable
          rows={report.data}
          columns={columns}
          rowKey={(row) => row.sourceId}
          caption="Curation sources"
          rowLabel={(row) => row.sourceName}
        />
      ) : null}
    </AsyncBoundary>
  );
}

type DailyProgressRow = CurationProgressReport["items"][number];
type FulfillmentEventRow = CurationProgressReport["events"][number];

function toggleSortState<K extends string>(
  currentKey: K,
  currentDir: SortDirection,
  nextKey: K,
  defaultDirForKey: (key: K) => SortDirection,
): [K, SortDirection] {
  if (currentKey === nextKey) {
    return [currentKey, currentDir === "asc" ? "desc" : "asc"];
  }
  return [nextKey, defaultDirForKey(nextKey)];
}

function ProgressReport() {
  const report = useApiResource(
    (signal) => getAdminCurationProgress(signal),
    "curation-progress",
  );
  const data: CurationProgressReport | null = report.data;
  const [dailySortKey, setDailySortKey] = useState<string>("day");
  const [dailySortDir, setDailySortDir] = useState<SortDirection>("desc");
  const [eventSortKey, setEventSortKey] = useState<string>("createdAt");
  const [eventSortDir, setEventSortDir] = useState<SortDirection>("desc");

  const sortedItems = useMemo(() => {
    if (!data) return [];
    const dir = dailySortDir === "asc" ? 1 : -1;
    return [...data.items].sort((a, b) => {
      let cmp: number;
      switch (dailySortKey) {
        case "title":
          cmp = a.title.localeCompare(b.title, undefined, { sensitivity: "base" });
          break;
        case "targetCount":
          cmp = a.targetCount - b.targetCount;
          break;
        case "availableCount":
          cmp = a.availableCount - b.availableCount;
          break;
        case "partialCount":
          cmp = a.partialCount - b.partialCount;
          break;
        case "missingCount":
          cmp = a.missingCount - b.missingCount;
          break;
        case "wantedCount":
          cmp = a.wantedCount - b.wantedCount;
          break;
        case "day":
        default:
          cmp = a.day.localeCompare(b.day);
          break;
      }
      if (cmp !== 0) return cmp * dir;
      return (
        b.day.localeCompare(a.day) ||
        a.title.localeCompare(b.title, undefined, { sensitivity: "base" })
      );
    });
  }, [data, dailySortKey, dailySortDir]);

  const sortedEvents = useMemo(() => {
    if (!data) return [];
    const dir = eventSortDir === "asc" ? 1 : -1;
    return [...data.events].sort((a, b) => {
      let cmp: number;
      switch (eventSortKey) {
        case "eventKind":
          cmp = a.eventKind.localeCompare(b.eventKind, undefined, {
            sensitivity: "base",
          });
          break;
        case "reference":
          cmp = `${a.artist} — ${a.title}`.localeCompare(
            `${b.artist} — ${b.title}`,
            undefined,
            {
              sensitivity: "base",
            },
          );
          break;
        case "cause":
          cmp = (a.cause ?? "").localeCompare(b.cause ?? "", undefined, {
            sensitivity: "base",
          });
          break;
        case "createdAt":
        default:
          cmp = a.createdAt.localeCompare(b.createdAt);
          break;
      }
      if (cmp !== 0) return cmp * dir;
      return b.createdAt.localeCompare(a.createdAt);
    });
  }, [data, eventSortKey, eventSortDir]);

  const dailyColumns: ReadonlyArray<Column<DailyProgressRow>> = [
    { key: "day", header: "Day", sortable: true, render: (row) => row.day },
    {
      key: "title",
      header: "Curation",
      sortable: true,
      render: (row) => <strong>{row.title}</strong>,
    },
    {
      key: "targetCount",
      header: "Targets",
      numeric: true,
      sortable: true,
      render: (row) => row.targetCount,
    },
    {
      key: "availableCount",
      header: "Available",
      numeric: true,
      sortable: true,
      render: (row) => row.availableCount,
    },
    {
      key: "partialCount",
      header: "Partial",
      numeric: true,
      sortable: true,
      render: (row) => row.partialCount,
    },
    {
      key: "missingCount",
      header: "Missing",
      numeric: true,
      sortable: true,
      render: (row) => row.missingCount,
    },
    {
      key: "wantedCount",
      header: "Wanted",
      numeric: true,
      sortable: true,
      render: (row) => row.wantedCount,
    },
  ];

  const eventColumns: ReadonlyArray<Column<FulfillmentEventRow>> = [
    {
      key: "createdAt",
      header: "When",
      sortable: true,
      render: (event) => event.createdAt,
    },
    {
      key: "eventKind",
      header: "Event",
      sortable: true,
      render: (event) => event.eventKind,
    },
    {
      key: "reference",
      header: "Reference",
      sortable: true,
      render: (event) => (
        <>
          {event.artist} — {event.title}
        </>
      ),
    },
    {
      key: "cause",
      header: "Cause",
      sortable: true,
      render: (event) => event.cause ?? "—",
    },
  ];

  return (
    <AsyncBoundary
      status={report.status}
      error={report.error}
      data={data}
      onRetry={report.reload}
      loadingLabel="Loading progress"
    >
      {data ? (
        <div className="stack">
          <h3>Daily completion</h3>
          <DataTable
            rows={sortedItems}
            columns={dailyColumns}
            rowKey={(row) => `${row.curationId}-${row.editionId}-${row.day}`}
            caption="Curation daily progress"
            sortKey={dailySortKey}
            sortDirection={dailySortDir}
            onSort={(key) => {
              const [nextKey, nextDir] = toggleSortState(
                dailySortKey,
                dailySortDir,
                key,
                (k) => (k === "title" ? "asc" : "desc"),
              );
              setDailySortKey(nextKey);
              setDailySortDir(nextDir);
            }}
          />
          <h3>Recent fulfillment</h3>
          <DataTable
            rows={sortedEvents}
            columns={eventColumns}
            rowKey={(event) =>
              `${event.referenceId}-${event.createdAt}-${event.eventKind}`
            }
            caption="Recent fulfillment events"
            sortKey={eventSortKey}
            sortDirection={eventSortDir}
            onSort={(key) => {
              const [nextKey, nextDir] = toggleSortState(
                eventSortKey,
                eventSortDir,
                key,
                (k) => (k === "createdAt" ? "desc" : "asc"),
              );
              setEventSortKey(nextKey);
              setEventSortDir(nextDir);
            }}
          />
        </div>
      ) : null}
    </AsyncBoundary>
  );
}

function escapeCsvCell(value: string): string {
  if (/[",\n\r]/.test(value)) {
    return `"${value.replace(/"/g, '""')}"`;
  }
  return value;
}

function formatPlannerCsv(plan: CurationAcquisitionPlan): string {
  const header = ["artist", "release", "acclaim", "affected-curations"];
  const rows = plan.items.map((item) => [
    item.artist,
    item.title,
    formatAcclaim(item.score),
    item.curationTitles.join(", "),
  ]);
  return `${[header, ...rows]
    .map((cells) => cells.map((cell) => escapeCsvCell(cell)).join(","))
    .join("\n")}\n`;
}

function PlannerReport() {
  const [budget, setBudget] = useState(10);
  const [strategy, setStrategy] = useState("highest-acclaim");
  const [includeIgnored, setIncludeIgnored] = useState(false);
  const plan = useMutation(planAdminCurationAcquisitions);
  const result: CurationAcquisitionPlan | null = plan.result;
  const columns: ReadonlyArray<Column<CurationAcquisitionPlan["items"][number]>> = [
    {
      key: "release",
      header: "Release",
      render: (row) => <strong>{row.title}</strong>,
    },
    { key: "artist", header: "Artist", render: (row) => row.artist },
    {
      key: "acclaim",
      header: "Acclaim",
      numeric: true,
      render: (row) => formatAcclaim(row.score),
    },
    {
      key: "lists",
      header: "Affected Curations",
      render: (row) => row.curationTitles.join(", ") || "—",
    },
    {
      key: "completes",
      header: "Completes",
      render: (row) => (row.completes.length ? row.completes.length : "—"),
    },
  ];
  return (
    <div className="stack">
      <form
        className="acclaim-filter"
        onSubmit={(event: FormEvent<HTMLFormElement>) => {
          event.preventDefault();
          void plan.run({
            budget,
            strategy,
            includeIgnored,
          });
        }}
      >
        <div className="acclaim-filter-row">
          <NumberInput
            label="Budget"
            value={budget}
            min={1}
            max={1000}
            onChange={(value) => setBudget(typeof value === "number" ? value : 10)}
          />
          <Select
            label="Strategy"
            value={strategy}
            data={STRATEGIES}
            onChange={(value) => setStrategy(value ?? "highest-acclaim")}
          />
          <Checkbox
            label="Include ignored"
            checked={includeIgnored}
            onChange={(event) => setIncludeIgnored(event.currentTarget.checked)}
          />
        </div>
        <div className="dialog-actions">
          <Button type="submit" variant="primary" pending={plan.pending}>
            Simulate plan
          </Button>
          <Button
            type="button"
            icon={<IconDownload size={15} />}
            disabled={!result || result.items.length === 0}
            onClick={() => {
              if (result) {
                downloadCsv(
                  `curation-planner-${result.strategy}.csv`,
                  formatPlannerCsv(result),
                );
              }
            }}
          >
            Export CSV
          </Button>
        </div>
        <MutationError error={plan.error} title="Plan not generated" />
      </form>
      <p className="muted-block">
        Recommendations are deterministic heuristics, not a proof of optimum. Saving or
        simulating a plan changes no holdings or media.
      </p>
      {result ? (
        <>
          <div className="chips">
            <StatusPill tone="info" label={`Strategy ${result.strategy}`} />
            <span className="chip">Budget {result.budget}</span>
            <span className="chip">Lists advanced {result.listsAdvanced}</span>
            <span className="chip">Lists completed {result.listsCompleted}</span>
            <span className="chip">Satisfied {result.requirementsSatisfied}</span>
            <span className="chip">New Artists {result.newArtists}</span>
          </div>
          <DataTable
            rows={result.items}
            columns={columns}
            rowKey={(row) => row.referenceId}
            caption="Proposed acquisitions"
            rowLabel={(row) => `${row.artist} — ${row.title}`}
          />
        </>
      ) : null}
    </div>
  );
}

function SavedViews({ current }: { current: ReportKey }) {
  const [name, setName] = useState("");
  const views = useApiResource(
    (signal) => listAdminCurationViews(signal),
    "curation-saved-views",
  );
  const create = useMutation(createAdminCurationView);
  const remove = useMutation(deleteAdminCurationView);
  return (
    <Panel title="Saved views">
      <form
        className="curation-saved-view-form"
        onSubmit={(event) => {
          event.preventDefault();
          if (!name.trim()) return;
          void (async () => {
            const result = await create.run({
              name: name.trim(),
              surface: "curation-reports",
              definition: { report: current },
            });
            if (result) {
              setName("");
              views.reload();
            }
          })();
        }}
      >
        <TextInput
          label="View name"
          value={name}
          onChange={(event) => setName(event.currentTarget.value)}
          placeholder="My missing overview"
          maxLength={200}
        />
        <Button type="submit" pending={create.pending}>
          Save current report
        </Button>
      </form>
      <MutationError error={create.error} title="View not saved" />
      {views.data ? (
        <ul className="curation-view-list">
          {views.data.map((view: CurationSavedView) => (
            <li key={view.id}>
              <span>
                <strong>{view.name}</strong>{" "}
                <span className="muted-block">{view.surface}</span>
              </span>
              <Button
                compact
                variant="ghost"
                icon={<IconTrash size={14} />}
                pending={remove.pending}
                onClick={() => {
                  void (async () => {
                    await remove.run(view.id);
                    views.reload();
                  })();
                }}
              >
                Delete
              </Button>
            </li>
          ))}
        </ul>
      ) : null}
      <MutationError error={remove.error} title="View not deleted" />
    </Panel>
  );
}

export function CurationsReportPage() {
  usePageTitle("Reports · Curations");
  const [params, setParams] = useSearchParams();
  const current = (params.get("report") as ReportKey | null) ?? "overview";
  const setReport = (report: ReportKey) => {
    const next = new URLSearchParams(params);
    next.set("report", report);
    setParams(next);
  };
  return (
    <>
      <PageHeader
        title="Curation reports"
        description="Overview, completion, overlap, source and progress analysis, plus the deterministic acquisition planner. Counts are current active-generation facts, not a synthetic historical trend."
      />
      <SavedViews current={current} />
      <Panel title="Reports" icon={<IconChartBar size={16} />}>
        <div className="tabs" role="tablist" aria-label="Curation reports">
          {REPORTS.map((report) => (
            <button
              key={report.key}
              type="button"
              role="tab"
              aria-selected={current === report.key}
              className={`tab${current === report.key ? " active" : ""}`}
              onClick={() => setReport(report.key)}
            >
              {report.label}
            </button>
          ))}
        </div>
        <div style={{ marginTop: 16 }}>
          {current === "overview" ? <OverviewReport /> : null}
          {current === "completion" ? <CompletionReport /> : null}
          {current === "appearances" ? <AppearancesReport /> : null}
          {current === "overlap" ? <OverlapReport /> : null}
          {current === "byArtist" ? <ByArtistReport /> : null}
          {current === "missingArtists" ? <MissingArtistsReport /> : null}
          {current === "decadeGenre" ? <DecadeGenreReport /> : null}
          {current === "sources" ? <SourcesReport /> : null}
          {current === "progress" ? <ProgressReport /> : null}
          {current === "planner" ? <PlannerReport /> : null}
        </div>
      </Panel>
    </>
  );
}
