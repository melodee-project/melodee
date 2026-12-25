import { useState, type FormEvent } from "react";
import { useSearchParams } from "react-router";
import { Checkbox, NumberInput, Select, TextInput } from "@mantine/core";
import { IconChartBar, IconTrash } from "@tabler/icons-react";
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
import { PageHeader, Panel, StatusPill } from "../../design-system/layout";
import { MetricGrid } from "../../design-system/MetricGrid";
import { AsyncBoundary, MutationError } from "../../design-system/AsyncBoundary";
import { Button } from "../../design-system/Button";
import { DataTable, type Column } from "../../design-system/DataTable";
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
            },
            {
              label: "Recognized Releases",
              value: String(data.distinctReleases),
              note: "Confirmed targets",
            },
            {
              label: "Fully satisfied",
              value: String(data.fullySatisfied),
              note: "All requirements available",
            },
            {
              label: "Outstanding",
              value: String(data.outstanding),
              note: "At least one gap",
            },
            {
              label: "Pending identities",
              value: String(data.pendingIdentities),
              note: "Needs match review",
            },
            {
              label: "Completed Curations",
              value: String(data.completedCurations),
              note: "No eligible gap",
            },
            {
              label: "Wanted",
              value: String(data.wanted),
              note: "Unfulfilled preference",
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

function ProgressReport() {
  const report = useApiResource(
    (signal) => getAdminCurationProgress(signal),
    "curation-progress",
  );
  const data: CurationProgressReport | null = report.data;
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
          <div className="table-scroll">
            <table>
              <caption>Curation daily progress</caption>
              <thead>
                <tr>
                  <th>Day</th>
                  <th>Curation</th>
                  <th>Targets</th>
                  <th>Available</th>
                  <th>Partial</th>
                  <th>Missing</th>
                  <th>Wanted</th>
                </tr>
              </thead>
              <tbody>
                {data.items.map((row) => (
                  <tr key={`${row.curationId}-${row.editionId}-${row.day}`}>
                    <td>{row.day}</td>
                    <td>{row.title}</td>
                    <td>{row.targetCount}</td>
                    <td>{row.availableCount}</td>
                    <td>{row.partialCount}</td>
                    <td>{row.missingCount}</td>
                    <td>{row.wantedCount}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <h3>Recent fulfillment</h3>
          <div className="table-scroll">
            <table>
              <caption>Recent fulfillment events</caption>
              <thead>
                <tr>
                  <th>When</th>
                  <th>Event</th>
                  <th>Reference</th>
                  <th>Cause</th>
                </tr>
              </thead>
              <tbody>
                {data.events.map((event) => (
                  <tr
                    key={`${event.referenceId}-${event.createdAt}-${event.eventKind}`}
                  >
                    <td>{event.createdAt}</td>
                    <td>{event.eventKind}</td>
                    <td>
                      {event.artist} — {event.title}
                    </td>
                    <td>{event.cause ?? "—"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      ) : null}
    </AsyncBoundary>
  );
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
