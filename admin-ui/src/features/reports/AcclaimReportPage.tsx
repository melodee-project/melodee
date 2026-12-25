import { useState, type FormEvent } from "react";
import { useSearchParams } from "react-router";
import {
  Checkbox,
  Drawer,
  MultiSelect,
  NumberInput,
  SegmentedControl,
  TextInput,
} from "@mantine/core";
import { IconFilter } from "@tabler/icons-react";
import {
  explainAdminAcclaim,
  getAdminAcclaimReport,
  listAdminCurations,
} from "../../api/endpoints";
import type { CurationAcclaimExplanation, CurationAcclaimItem } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import { PageHeader, Panel, StatusPill } from "../../design-system/layout";
import { AsyncBoundary } from "../../design-system/AsyncBoundary";
import { Button } from "../../design-system/Button";
import { DataTable, type Column } from "../../design-system/DataTable";

type Mode = "global" | "filter" | "selected";

const MODES = [
  { value: "global", label: "Overall Acclaim" },
  { value: "filter", label: "Filter global results" },
  { value: "selected", label: "Score using selected Curations" },
];

function selectedIds(params: URLSearchParams): string[] {
  return params.getAll("curationId");
}

export function AcclaimReportPage() {
  usePageTitle("Reports · Acclaim");
  const [params, setParams] = useSearchParams();
  const mode = (params.get("mode") as Mode | null) ?? "global";
  const [modeValue, setModeValue] = useState<Mode>(mode);
  const [curationIds, setCurationIds] = useState<string[]>(selectedIds(params));
  const [limit, setLimit] = useState<number>(Number(params.get("limit") ?? 10));
  const [missing, setMissing] = useState(params.get("missing") === "true");
  const [genre, setGenre] = useState(params.get("genre") ?? "");
  const [minSupport, setMinSupport] = useState<number>(
    Number(params.get("minSupport") ?? 0),
  );
  const [boundary, setBoundary] = useState(
    params.get("includeBoundaryTies") === "true",
  );
  const [selectedReference, setSelectedReference] = useState<string | null>(null);

  const curations = useApiResource(
    (signal) => listAdminCurations({ state: "active" }, signal),
    "acclaim-curations",
  );
  const report = useApiResource(
    (signal) =>
      getAdminAcclaimReport(
        {
          scoreScope: modeValue === "selected" ? "selected" : "global",
          curationIds: modeValue === "global" ? [] : curationIds,
          limit,
          missing,
          genre: genre.trim() || undefined,
          minSupport: minSupport > 0 ? minSupport : undefined,
          includeBoundaryTies: boundary,
        },
        signal,
      ),
    `acclaim:${modeValue}:${curationIds.join(",")}:${limit}:${missing}:${genre}:${minSupport}:${boundary}`,
  );
  const explanation = useApiResource(
    (signal) =>
      selectedReference
        ? explainAdminAcclaim(selectedReference, signal)
        : Promise.resolve(null as CurationAcclaimExplanation | null),
    `acclaim-explanation:${selectedReference ?? "none"}`,
    { enabled: Boolean(selectedReference) },
  );

  const submit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const next = new URLSearchParams();
    next.set("mode", modeValue);
    for (const id of curationIds) next.append("curationId", id);
    if (limit !== 10) next.set("limit", String(limit));
    if (missing) next.set("missing", "true");
    if (genre.trim()) next.set("genre", genre.trim());
    if (minSupport > 0) next.set("minSupport", String(minSupport));
    if (boundary) next.set("includeBoundaryTies", "true");
    setParams(next);
  };

  const columns: ReadonlyArray<Column<CurationAcclaimItem>> = [
    {
      key: "rank",
      header: "Rank",
      render: (item) => (item.rank ? `#${item.rank}` : "—"),
    },
    {
      key: "release",
      header: "Release",
      render: (item) => (
        <div>
          <strong>{item.title}</strong>
          <div className="muted-block">
            {item.artist}
            {item.year ? ` · ${item.year}` : ""}
          </div>
        </div>
      ),
    },
    {
      key: "score",
      header: "Acclaim",
      numeric: true,
      render: (item) => (
        <span title={`${item.score} (${item.scoreMicros} micro-points)`}>
          <strong>{item.displayScore}</strong>
        </span>
      ),
    },
    {
      key: "support",
      header: "Curations / sources",
      numeric: true,
      render: (item) => `${item.curationCount} / ${item.publisherCount}`,
    },
    {
      key: "best",
      header: "Best rank",
      numeric: true,
      render: (item) => (item.bestRank ? `#${item.bestRank}` : "—"),
    },
    {
      key: "status",
      header: "Collection",
      render: (item) => <StatusPill tone="neutral" label={item.status} />,
    },
    {
      key: "accolades",
      header: "Accolades",
      render: (item) => item.accolades.join(", ") || "—",
    },
  ];

  return (
    <>
      <PageHeader
        title="Acclaim"
        description="Rank Releases by exact corpus recognition. Overall Acclaim uses the active global generation; scoring with selected Curations recomputes their cohort; filtering keeps the global scores."
      />
      <Panel title="Scope" icon={<IconFilter size={16} />}>
        <form className="acclaim-filter" onSubmit={submit}>
          <SegmentedControl
            value={modeValue}
            onChange={(value) => setModeValue(value as Mode)}
            data={MODES}
            aria-label="Acclaim scope mode"
          />
          {modeValue !== "global" ? (
            <MultiSelect
              label="Curations"
              data={(curations.data ?? []).map((curation) => ({
                value: curation.id,
                label: curation.title,
              }))}
              value={curationIds}
              onChange={setCurationIds}
              searchable
              placeholder="Choose one or more Curations"
            />
          ) : null}
          <div className="acclaim-filter-row">
            <NumberInput
              label="Limit"
              value={limit}
              min={1}
              max={100}
              onChange={(value) => setLimit(typeof value === "number" ? value : 10)}
            />
            <NumberInput
              label="Minimum support"
              value={minSupport}
              min={0}
              max={1000}
              onChange={(value) => setMinSupport(typeof value === "number" ? value : 0)}
            />
            <TextInput
              label="Genre"
              value={genre}
              onChange={(event) => setGenre(event.currentTarget.value)}
              placeholder="Progressive Metal"
            />
            <Checkbox
              label="Only missing"
              checked={missing}
              onChange={(event) => setMissing(event.currentTarget.checked)}
            />
            <Checkbox
              label="Include boundary ties"
              checked={boundary}
              onChange={(event) => setBoundary(event.currentTarget.checked)}
            />
          </div>
          <div className="dialog-actions">
            <Button type="submit" variant="primary">
              Apply
            </Button>
          </div>
        </form>
        <p className="muted-block">
          These are recommendations about corpus recognition, not ownership or play
          counts. Unscored tracking-only memberships never receive a fabricated numeric
          rank.
        </p>
      </Panel>
      <AsyncBoundary
        status={report.status}
        error={report.error}
        data={report.data}
        onRetry={report.reload}
        forbiddenCapability="admin_reports"
        loadingLabel="Loading Acclaim"
      >
        {report.data ? (
          <Panel
            title={`${report.data.scoreScope === "selected" ? "Selected-cohort" : "Global"} Acclaim`}
            sub={`Generation ${report.data.generationId.slice(0, 8)} · profile ${report.data.profileVersion} · ${report.data.total} scored references · cohort ${report.data.cohortSize}`}
          >
            <DataTable
              rows={report.data.items}
              columns={columns}
              rowKey={(row) => row.referenceId}
              caption="Acclaim results"
              rowLabel={(row) => `${row.artist} — ${row.title}`}
              onOpen={(row) => setSelectedReference(row.referenceId)}
            />
          </Panel>
        ) : null}
      </AsyncBoundary>
      <Drawer
        opened={Boolean(selectedReference)}
        onClose={() => setSelectedReference(null)}
        title="Acclaim explanation"
        size="xl"
      >
        <AsyncBoundary
          status={explanation.status}
          error={explanation.error}
          data={explanation.data}
          onRetry={explanation.reload}
          loadingLabel="Loading explanation"
        >
          {explanation.data ? (
            <div className="stack">
              <div>
                <h2>{explanation.data.title}</h2>
                <div className="muted-block">
                  {explanation.data.artist}
                  {explanation.data.year ? ` · ${explanation.data.year}` : ""}
                </div>
              </div>
              <div className="chips">
                <span className="chip">
                  Exact {explanation.data.score} ({explanation.data.scoreMicros}{" "}
                  micro-points)
                </span>
                <span className="chip">Display {explanation.data.displayScore}</span>
                {explanation.data.rank ? (
                  <span className="chip">Global #{explanation.data.rank}</span>
                ) : null}
                {explanation.data.accolades.map((accolade) => (
                  <StatusPill key={accolade} tone="info" label={accolade} />
                ))}
              </div>
              <p className="muted-block">
                {explanation.data.curationCount} Curation memberships;{" "}
                {explanation.data.scoringCount} scored;{" "}
                {explanation.data.publisherCount} publishers. First places:{" "}
                {explanation.data.firstPlaces}; top ten: {explanation.data.topTenCount};
                best rank:{" "}
                {explanation.data.bestRank ? `#${explanation.data.bestRank}` : "—"}.
              </p>
              <div className="table-scroll">
                <table>
                  <caption>Contributing exact scores</caption>
                  <thead>
                    <tr>
                      <th>Curation</th>
                      <th>Source</th>
                      <th>Rank</th>
                      <th>State</th>
                      <th>Exact contribution</th>
                      <th>Weights</th>
                    </tr>
                  </thead>
                  <tbody>
                    {explanation.data.contributions.map((contribution) => (
                      <tr
                        key={`${contribution.curationId}-${contribution.entryId ?? "none"}`}
                      >
                        <td>{contribution.curationTitle}</td>
                        <td>{contribution.sourceName}</td>
                        <td>
                          {contribution.rank
                            ? `#${contribution.rank}`
                            : (contribution.tier ?? "—")}
                        </td>
                        <td>{contribution.inclusionState}</td>
                        <td title={`${contribution.scoreMicros} micro-points`}>
                          {contribution.score}
                        </td>
                        <td>
                          {contribution.curationWeight} × {contribution.sourceWeight}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
              <p className="muted-block">
                Each row shows the exact eligible contribution. Tracking-only
                memberships are listed but contribute no points; they never receive an
                invented rank.
              </p>
            </div>
          ) : null}
        </AsyncBoundary>
      </Drawer>
    </>
  );
}
