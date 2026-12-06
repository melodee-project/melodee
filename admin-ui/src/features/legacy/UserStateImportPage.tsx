import { useMemo, useState } from "react";
import {
  IconAlertTriangle,
  IconFileImport,
  IconRefresh,
  IconUpload,
} from "@tabler/icons-react";
import {
  applyUserStateImport,
  getUserStateImport,
  listAdminAccounts,
  listUserStateImports,
  previewUserStateImport,
} from "../../api/endpoints";
import type {
  ImportPlan,
  ImportPlanDetail,
  ImportPlanItem,
  ImportPreviewResponse,
  ImportStats,
  UserStateDocument,
} from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import {
  ForbiddenState,
  MutationError,
  EmptyState,
} from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button } from "../../design-system/Button";
import {
  KeyValueList,
  Notice,
  PageHeader,
  Panel,
  ProgressBar,
  StatusPill,
} from "../../design-system/layout";
import { MetricGrid, type Metric } from "../../design-system/MetricGrid";

const MAX_IMPORT_BYTES = 8 * 1024 * 1024;
const APPLY_BATCH = 200;
const MAX_BATCHES = 500;

type ParsedDocument = {
  document: UserStateDocument | null;
  error: string | null;
  counts: {
    favorites: number;
    ratings: number;
    dislikes: number;
    events: number;
    summaries: number;
    artistFavorites: number;
    artistRatings: number;
    releaseFavorites: number;
    releaseRatings: number;
    artistDislikes: number;
    releaseDislikes: number;
    trackPins: number;
    artistPins: number;
    releasePins: number;
  } | null;
};

function count(value: unknown): number {
  return Array.isArray(value) ? value.length : 0;
}

function parseDocument(text: string): ParsedDocument {
  if (text.trim().length === 0) {
    return { document: null, error: null, counts: null };
  }
  if (new TextEncoder().encode(text).byteLength > MAX_IMPORT_BYTES) {
    return {
      document: null,
      error: "The document exceeds the 8 MiB upload bound.",
      counts: null,
    };
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    return {
      document: null,
      error: "The document is not valid JSON. No request was made.",
      counts: null,
    };
  }
  if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
    return {
      document: null,
      error: "The portable document must be a JSON object.",
      counts: null,
    };
  }
  const record = parsed as Record<string, unknown>;
  if (record.schema !== "melodee-user-state/1") {
    return {
      document: null,
      error: "Expected the melodee-user-state/1 schema.",
      counts: null,
    };
  }
  const history =
    typeof record.history === "object" && record.history !== null
      ? (record.history as Record<string, unknown>)
      : {};
  return {
    document: parsed as UserStateDocument,
    error: null,
    counts: {
      favorites: count(record.favorites),
      ratings: count(record.ratings),
      dislikes: count(record.dislikes),
      events: count(history.events),
      summaries: count(history.summaries),
      artistFavorites: count(record.artistFavorites),
      artistRatings: count(record.artistRatings),
      releaseFavorites: count(record.releaseFavorites),
      releaseRatings: count(record.releaseRatings),
      artistDislikes: count(record.artistDislikes),
      releaseDislikes: count(record.releaseDislikes),
      trackPins: count(record.trackPins),
      artistPins: count(record.artistPins),
      releasePins: count(record.releasePins),
    },
  };
}

const PLAN_COLUMNS: ReadonlyArray<Column<ImportPlan>> = [
  {
    key: "created",
    header: "Created",
    render: (plan) => new Date(plan.createdAtMillis).toLocaleString(),
  },
  {
    key: "target",
    header: "Target account",
    render: (plan) => <span className="mono small">{plan.targetAccountId}</span>,
  },
  {
    key: "status",
    header: "Status",
    render: (plan) => <StatusPill tone={planTone(plan.status)} label={plan.status} />,
  },
  { key: "items", header: "Items", numeric: true, render: (plan) => plan.itemCount },
  {
    key: "applied",
    header: "Applied",
    numeric: true,
    render: (plan) => plan.appliedCount,
  },
  {
    key: "unresolved",
    header: "Unresolved",
    numeric: true,
    render: (plan) => plan.unresolvedCount,
  },
];

const ITEM_COLUMNS: ReadonlyArray<Column<ImportPlanItem>> = [
  {
    key: "kind",
    header: "Kind",
    render: (item) => <span className="mono row-strong">{item.kind}</span>,
  },
  { key: "decision", header: "Decision", render: (item) => item.decision },
  {
    key: "source",
    header: "Legacy reference",
    render: (item) => <span className="mono small">{item.sourceRef ?? "—"}</span>,
  },
  { key: "detail", header: "Detail", render: (item) => item.detail ?? "—" },
];

function newImportKey(): string {
  const cryptoApi = globalThis.crypto;
  if (cryptoApi && typeof cryptoApi.randomUUID === "function") {
    return cryptoApi.randomUUID();
  }
  return `import-${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
}

function planTone(status: string): "neutral" | "success" | "warning" | "info" {
  if (status === "applied") return "success";
  if (status === "preview") return "info";
  return "neutral";
}

export function UserStateImportPage() {
  usePageTitle("User State Import");
  const capabilities = useCapabilities();
  const denied = capabilities.check("admin_accounts") === "denied";
  const accounts = useApiResource(
    (signal) => listAdminAccounts(100, null, "", signal),
    "user-state-accounts",
  );
  const recent = useApiResource(
    (signal) => listUserStateImports(10, signal),
    "user-state-recent-imports",
  );
  const [text, setText] = useState("");
  const [fileName, setFileName] = useState<string | null>(null);
  const [targetAccountId, setTargetAccountId] = useState("");
  const [preview, setPreview] = useState<ImportPreviewResponse | null>(null);
  const [detail, setDetail] = useState<ImportPlanDetail | null>(null);
  const [appliedTotal, setAppliedTotal] = useState(0);
  const [remaining, setRemaining] = useState(0);
  const [planRevision, setPlanRevision] = useState(0);
  const parsed = useMemo(() => parseDocument(text), [text]);

  const previewMutation = useMutation(
    (document: UserStateDocument, account: string, key: string) =>
      previewUserStateImport(document, account, key),
    { timeoutMs: 90_000 },
  );
  const openPlan = useMutation((planId: string) => getUserStateImport(planId), {
    timeoutMs: 45_000,
  });
  const applyMutation = useMutation(
    async (planId: string, revision: number) => {
      let current = revision;
      let total = 0;
      let left = 0;
      for (let batch = 0; batch < MAX_BATCHES; batch += 1) {
        const result = await applyUserStateImport(planId, current, APPLY_BATCH);
        current = result.planRevision;
        total = result.appliedTotal;
        left = result.remaining;
        setPlanRevision(current);
        setAppliedTotal(total);
        setRemaining(left);
        if (result.status === "applied") break;
      }
      const plan = await getUserStateImport(planId);
      setPlanRevision(plan.plan.planRevision);
      return { plan, total, left };
    },
    { timeoutMs: 300_000 },
  );

  const onFile = async (file: File | undefined) => {
    if (!file) return;
    setFileName(file.name);
    setPreview(null);
    setDetail(null);
    if (file.size > MAX_IMPORT_BYTES) {
      setText("");
      return;
    }
    setText(await file.text());
  };

  const onPreview = async () => {
    if (!parsed.document || !targetAccountId) return;
    setPreview(null);
    setDetail(null);
    setAppliedTotal(0);
    setRemaining(0);
    setPlanRevision(0);
    const result = await previewMutation.run(
      parsed.document,
      targetAccountId,
      newImportKey(),
    );
    if (result) {
      setPreview(result);
      setPlanRevision(result.plan.planRevision);
    }
  };

  const onApply = async () => {
    if (!preview) return;
    const revision = planRevision || preview.plan.planRevision;
    const result = await applyMutation.run(preview.plan.id, revision);
    if (result) {
      setDetail(result.plan);
      recent.reload();
    }
  };

  const onOpenPlan = async (planId: string) => {
    const result = await openPlan.run(planId);
    if (!result) return;
    setDetail(result);
    setPreview(null);
    setAppliedTotal(result.plan.appliedCount);
    setRemaining(Math.max(result.plan.itemCount - result.plan.appliedCount, 0));
    setPlanRevision(result.plan.planRevision);
  };

  const conflicts = preview?.conflicts ?? [];
  const unresolved = preview?.unresolved ?? [];
  const stats: ImportStats | null = detail?.stats ?? preview?.stats ?? null;
  const outcomeMetrics: Metric[] = stats
    ? [
        {
          label: "Added",
          value: stats.added,
          note: "Applied by this plan",
          tone: "success" as const,
        },
        {
          label: "Already existed",
          value: stats.alreadyExisted,
          note: "Skipped or newer local fact",
          tone: "info" as const,
        },
        {
          label: "Conflicts",
          value: stats.conflicts,
          note: "Found; local value kept",
          tone: stats.conflicts > 0 ? ("warning" as const) : ("neutral" as const),
        },
        {
          label: "Pending",
          value: stats.pending,
          note: "Not applied yet",
          tone: stats.pending > 0 ? ("warning" as const) : ("neutral" as const),
        },
        {
          label: "Unresolved items",
          value: stats.unresolved,
          note: "No unique Track match",
          tone: stats.unresolved > 0 ? ("danger" as const) : ("success" as const),
        },
      ]
    : [];
  const missingMetrics: Metric[] = stats
    ? [
        {
          label: "Missing Tracks",
          value: stats.missingTracks,
          note: "Distinct legacy references",
          tone: stats.missingTracks > 0 ? ("warning" as const) : ("success" as const),
        },
        {
          label: "Missing Artists",
          value: stats.missingArtists,
          note: "Distinct artist hints",
          tone: stats.missingArtists > 0 ? ("warning" as const) : ("success" as const),
        },
        {
          label: "Missing Releases",
          value: stats.missingReleases,
          note: "Distinct Release hints",
          tone: stats.missingReleases > 0 ? ("warning" as const) : ("success" as const),
        },
      ]
    : [];
  const accountsList = accounts.data?.items ?? [];
  const documentReady = parsed.document !== null && targetAccountId.trim().length > 0;

  return (
    <>
      <PageHeader
        title="User State Import"
        description="Import legacy likes, dislikes, 1–5 ratings and play history as a repeatable, reviewable plan. Re-run the preview after the catalog grows to match references that were pending before."
      />
      <Notice
        tone="info"
        icon={<IconFileImport size={16} />}
        title="Repeatable and additive"
      >
        A preview writes no listener facts. Apply is revision-bound and bounded per
        batch. Already-present facts are reported as skipped, unresolved legacy
        references stay pending, and a later preview matches them again.
      </Notice>
      {denied ? (
        <Notice tone="warning" title="User-state import is restricted">
          The server reports that this account lacks{" "}
          <span className="mono">admin_accounts</span>.
        </Notice>
      ) : null}

      <div className="split">
        <div className="stack">
          <Panel title="1. Portable document" icon={<IconUpload size={17} />}>
            <div className="field">
              <label htmlFor="user-state-file">Choose a JSON file</label>
              <input
                id="user-state-file"
                type="file"
                accept="application/json,.json"
                onChange={(event) => {
                  void onFile(event.target.files?.[0]);
                }}
              />
              {fileName ? (
                <small className="muted">
                  Loaded <span className="mono">{fileName}</span>
                </small>
              ) : null}
            </div>
            <div className="field">
              <label htmlFor="user-state-text">Or paste UTF-8 JSON</label>
              <textarea
                id="user-state-text"
                rows={8}
                className="mono"
                value={text}
                spellCheck={false}
                onChange={(event) => {
                  setText(event.target.value);
                  setPreview(null);
                  setDetail(null);
                }}
              />
            </div>
            {parsed.error ? (
              <Notice tone="warning" title="Document not accepted">
                {parsed.error}
              </Notice>
            ) : null}
            {parsed.counts ? (
              <KeyValueList
                items={[
                  { term: "Favorites", value: parsed.counts.favorites },
                  { term: "Ratings", value: parsed.counts.ratings },
                  { term: "Dislikes", value: parsed.counts.dislikes },
                  { term: "Artist favorites", value: parsed.counts.artistFavorites },
                  { term: "Artist ratings", value: parsed.counts.artistRatings },
                  { term: "Release favorites", value: parsed.counts.releaseFavorites },
                  { term: "Release ratings", value: parsed.counts.releaseRatings },
                  { term: "Artist dislikes", value: parsed.counts.artistDislikes },
                  { term: "Release dislikes", value: parsed.counts.releaseDislikes },
                  { term: "Track pins", value: parsed.counts.trackPins },
                  { term: "Artist pins", value: parsed.counts.artistPins },
                  { term: "Release pins", value: parsed.counts.releasePins },
                  { term: "Play events", value: parsed.counts.events },
                  { term: "Play summaries", value: parsed.counts.summaries },
                ]}
              />
            ) : null}
          </Panel>

          <Panel title="2. Target account" icon={<IconFileImport size={17} />}>
            <div className="field">
              <label htmlFor="user-state-account">Native account</label>
              <select
                id="user-state-account"
                value={targetAccountId}
                disabled={denied || accounts.status !== "ready"}
                onChange={(event) => {
                  setTargetAccountId(event.target.value);
                  setPreview(null);
                  setDetail(null);
                }}
              >
                <option value="">Select an account…</option>
                {accountsList.map((account) => (
                  <option key={account.id} value={account.id}>
                    {account.displayName} ({account.status})
                  </option>
                ))}
              </select>
            </div>
            <span className="muted small">
              {accounts.status === "loading"
                ? "Loading accounts…"
                : `${accountsList.length} account(s) available.`}
            </span>
            {denied ? <ForbiddenState capability="admin_accounts" /> : null}
          </Panel>
        </div>

        <div className="stack">
          <Panel title="3. Preview" icon={<IconRefresh size={17} />}>
            <div className="button-row">
              <Button
                variant="primary"
                disabled={!documentReady || previewMutation.pending || denied}
                onClick={() => {
                  void onPreview();
                }}
              >
                {previewMutation.pending ? "Building plan…" : "Preview plan"}
              </Button>
            </div>
            <MutationError error={previewMutation.error} />
            {preview ? (
              <>
                <KeyValueList
                  items={[
                    {
                      term: "Plan",
                      value: <span className="mono">{preview.plan.id}</span>,
                    },
                    {
                      term: "Status",
                      value: (
                        <StatusPill
                          tone={planTone(preview.plan.status)}
                          label={preview.plan.status}
                        />
                      ),
                    },
                    { term: "Items", value: preview.plan.itemCount },
                    { term: "Conflicts", value: preview.plan.conflictCount },
                    { term: "Unresolved", value: preview.plan.unresolvedCount },
                    {
                      term: "Revision",
                      value: preview.plan.planRevision,
                    },
                    {
                      term: "Source",
                      value: (
                        <span className="mono">
                          {preview.plan.sourceNamespace}/{preview.plan.sourceInstance}
                        </span>
                      ),
                    },
                  ]}
                />
                {conflicts.length > 0 ? (
                  <Notice tone="warning" title={`${conflicts.length} conflict(s)`}>
                    Conflicts are not applied. A newer local fact always wins; review
                    the listed items before re-running with a corrected document.
                  </Notice>
                ) : null}
              </>
            ) : (
              <EmptyState title="No plan yet">
                Load a document and select a target account, then preview.
              </EmptyState>
            )}
          </Panel>

          <Panel title="4. Apply" icon={<IconUpload size={17} />}>
            <div className="button-row">
              <Button
                variant="primary"
                disabled={
                  !preview ||
                  applyMutation.pending ||
                  denied ||
                  detail?.plan.status === "applied"
                }
                onClick={() => {
                  void onApply();
                }}
              >
                {applyMutation.pending
                  ? `Applying… ${appliedTotal} applied, ${remaining} remaining`
                  : "Apply plan"}
              </Button>
            </div>
            <MutationError error={applyMutation.error} />
            {detail ? (
              <KeyValueList
                items={[
                  {
                    term: "Status",
                    value: (
                      <StatusPill
                        tone={planTone(detail.plan.status)}
                        label={detail.plan.status}
                      />
                    ),
                  },
                  { term: "Applied", value: detail.plan.appliedCount },
                  {
                    term: "Remaining",
                    value: Math.max(
                      detail.plan.itemCount - detail.plan.appliedCount,
                      0,
                    ),
                  },
                  { term: "Conflicts", value: detail.plan.conflictCount },
                  { term: "Unresolved", value: detail.plan.unresolvedCount },
                ]}
              />
            ) : preview ? (
              <span className="muted small">
                Applying a plan changes only the selected account's listener state.
              </span>
            ) : (
              <span className="muted small">Preview a plan before applying.</span>
            )}
          </Panel>
        </div>
      </div>

      {stats ? (
        <Panel title="Import statistics" icon={<IconFileImport size={17} />}>
          <div className="split">
            <div className="field">
              <label>Found</label>
              <ProgressBar percent={stats.foundPercent} label="Found" />
              <small className="muted">
                Every legacy fact matched to a canonical Track.
              </small>
            </div>
            <div className="field">
              <label>Completed</label>
              <ProgressBar
                percent={stats.completedPercent}
                label="Completed"
                tone={stats.completedPercent < 100 ? "warning" : "default"}
              />
              <small className="muted">
                Applied, already present, or protected by a newer local fact. 100% means
                everything was found and accounted for.
              </small>
            </div>
          </div>
          <h3 className="section-title">Outcome</h3>
          <MetricGrid metrics={outcomeMetrics} />
          <h3 className="section-title">Missing</h3>
          <MetricGrid metrics={missingMetrics} />
          <Notice tone="info">
            Missing counts are distinct legacy Tracks, Artists and Releases without a
            unique catalog match. They stay pending and are retried on the next preview
            after the catalog grows.
          </Notice>
        </Panel>
      ) : null}

      <Panel title="Recent import plans" icon={<IconRefresh size={17} />} flush>
        {recent.data && recent.data.items.length > 0 ? (
          <DataTable
            rows={recent.data.items}
            columns={PLAN_COLUMNS}
            rowKey={(plan) => plan.id}
            caption="Recent user-state import plans"
            onOpen={(plan) => {
              void onOpenPlan(plan.id);
            }}
          />
        ) : (
          <div className="panel-body">
            <span className="muted small">
              {recent.status === "loading"
                ? "Loading recent plans…"
                : "No import plans yet."}
            </span>
          </div>
        )}
      </Panel>
      <MutationError error={openPlan.error} />

      {conflicts.length > 0 ? (
        <Panel title="Conflicts" flush>
          <DataTable
            rows={conflicts}
            columns={ITEM_COLUMNS}
            rowKey={(item) => `conflict-${item.ordinal}`}
            caption="Import plan conflicts"
          />
        </Panel>
      ) : null}
      {unresolved.length > 0 ? (
        <Panel title="Unresolved legacy references" flush>
          <Notice tone="info" icon={<IconAlertTriangle size={16} />}>
            {unresolved.length < (preview?.plan.unresolvedCount ?? 0)
              ? `Showing the first ${unresolved.length} of ${preview?.plan.unresolvedCount ?? 0} pending references. `
              : ""}
            These references did not reach a unique catalog match. They stay pending and
            are matched again on a later preview after the catalog grows.
          </Notice>
          <DataTable
            rows={unresolved}
            columns={ITEM_COLUMNS}
            rowKey={(item) => `unresolved-${item.ordinal}`}
            caption="Unresolved legacy references"
          />
        </Panel>
      ) : null}
    </>
  );
}
