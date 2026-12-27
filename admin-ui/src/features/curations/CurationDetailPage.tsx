import { useEffect, useRef, useState, type FormEvent } from "react";
import { Link, useParams, useSearchParams } from "react-router";
import { Checkbox, NumberInput, Select, Textarea, TextInput } from "@mantine/core";
import {
  IconArchive,
  IconArrowLeft,
  IconBookmark,
  IconBookmarkFilled,
  IconDownload,
  IconEdit,
  IconLayoutGrid,
  IconLink,
  IconPhoto,
  IconRefresh,
  IconRestore,
  IconSearch,
  IconTable,
} from "@tabler/icons-react";
import {
  activateAdminCurationEdition,
  archiveAdminCuration,
  exportAdminCuration,
  getAdminCuration,
  getAdminCurationReference,
  listAdminCurationEditions,
  listAdminCurationEntries,
  listOwnerArtworks,
  reconcileAdminCurations,
  restoreAdminCuration,
  setAdminCurationPreference,
  updateAdminCuration,
} from "../../api/endpoints";
import type { Curation, CurationEntry, CurationEdition } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { usePageTitle } from "../../shared/usePageTitle";
import { downloadJson } from "../../shared/download";
import { formatDateTime, parseTimestamp } from "../../shared/format";
import { PageHeader, Panel, StatusPill } from "../../design-system/layout";
import { AsyncBoundary, MutationError } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";
import { DataTable, type Column } from "../../design-system/DataTable";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import { ArtworkPlaceholder, ArtworkThumbnail } from "../catalog/ArtworkThumbnail";
import { LinkCurationReleaseDialog } from "./LinkCurationReleaseDialog";
import {
  collectionLabel,
  entryDisplayRank,
  formatAcclaim,
  matchStateLabel,
  preferenceLabel,
} from "./curationFormat";

type TabKey = "all" | "inLibrary" | "missing" | "wanted";

const TABS: ReadonlyArray<{ key: TabKey; label: string }> = [
  { key: "all", label: "All releases" },
  { key: "inLibrary", label: "In library" },
  { key: "missing", label: "Missing" },
  { key: "wanted", label: "Wanted" },
];

function toneForStatus(value: string): "success" | "warning" | "danger" | "neutral" {
  if (value === "in_library") return "success";
  if (value === "partial") return "warning";
  if (value === "missing" || value === "unavailable") return "danger";
  return "neutral";
}

function PreferenceToggle({
  referenceId,
  preference,
  status,
  onChanged,
}: {
  referenceId: string | null | undefined;
  preference: string;
  status: string;
  onChanged: () => void;
}) {
  const [confirming, setConfirming] = useState(false);
  const mutation = useMutation(async (target: "neutral" | "wanted") => {
    if (!referenceId) return target;
    const reference = await getAdminCurationReference(referenceId);
    await setAdminCurationPreference(referenceId, {
      preference: target,
      expectedRevision: reference.preferenceRevision,
      reason: "Curation detail bookmark",
    });
    return target;
  });
  if (!referenceId) {
    return <span className="muted-block">Unmatched</span>;
  }
  if (status === "in_library" && preference === "neutral") {
    return <span className="muted-block">—</span>;
  }
  const ignored = preference === "ignored";
  const wanted = preference === "wanted";
  const target = ignored || wanted ? "neutral" : "wanted";
  const label = ignored ? "Restore" : wanted ? "Remove Wanted" : "Mark wanted";
  const click = async () => {
    if (ignored) {
      setConfirming(true);
      return;
    }
    const result = await mutation.run(target);
    if (result) onChanged();
  };
  return (
    <div className="curation-preference">
      <Button
        compact
        variant={wanted ? "primary" : "secondary"}
        icon={wanted ? <IconBookmarkFilled size={14} /> : <IconBookmark size={14} />}
        pending={mutation.pending}
        onClick={() => void click()}
      >
        {label}
      </Button>
      {preference !== "neutral" ? (
        <span className="muted-block">{preferenceLabel(preference)}</span>
      ) : null}
      <MutationError error={mutation.error} title="Preference not changed" />
      <ConfirmDialog
        opened={confirming}
        title="Restore this reference?"
        intro="Ignored references are hidden from default acquisition queues. Restoring returns the reference to Neutral; it does not automatically make it Wanted."
        entity={{ label: "Reference", value: referenceId }}
        confirmLabel="Restore to Neutral"
        pending={mutation.pending}
        error={mutation.error}
        onCancel={() => setConfirming(false)}
        onConfirm={() => {
          void (async () => {
            const result = await mutation.run("neutral");
            setConfirming(false);
            if (result) onChanged();
          })();
        }}
      />
    </div>
  );
}

function CurationMedia({ curationId }: { curationId: string }) {
  const customCover = useApiResource(
    (signal) =>
      listOwnerArtworks(
        { ownerKind: "curation", ownerId: curationId, current: "primary" },
        1,
        null,
        signal,
      ),
    `curation-cover:${curationId}`,
  );
  const collage = useApiResource(
    (signal) => listAdminCurationEntries(curationId, { tab: "all", limit: 4 }, signal),
    `curation-collage:${curationId}`,
  );
  if (customCover.data?.items.some((item) => item.current)) {
    return (
      <div className="curation-collage single">
        <ArtworkThumbnail ownerKind="curation" ownerId={curationId} large />
      </div>
    );
  }
  const entries = collage.data?.entries ?? [];
  const releaseIds = entries
    .map((entry) => entry.releaseId)
    .filter((value): value is string => Boolean(value))
    .slice(0, 4);
  if (releaseIds.length === 0) {
    return (
      <div className="curation-collage single">
        <ArtworkThumbnail ownerKind="curation" ownerId={curationId} large />
      </div>
    );
  }
  return (
    <div className="curation-collage" aria-label="First four Release covers">
      {releaseIds.map((releaseId) => (
        <ArtworkThumbnail key={releaseId} ownerKind="release" ownerId={releaseId} />
      ))}
    </div>
  );
}

function CompletionBars({ curation }: { curation: Curation }) {
  const total = curation.targetCount;
  const eligible = Math.max(0, total - curation.ignored);
  const rawActual = total > 0 ? Math.round((curation.inLibrary / total) * 100) : 0;
  const actual =
    total === 0 ? 0 : curation.inLibrary < total ? Math.min(99, rawActual) : 100;
  const rawAdjusted =
    eligible > 0 ? Math.round((curation.inLibrary / eligible) * 100) : 0;
  const adjusted =
    eligible === 0
      ? 0
      : curation.inLibrary < eligible
        ? Math.min(99, rawAdjusted)
        : 100;
  return (
    <div className="curation-completion">
      <div>
        <div className="curation-completion-label">
          <span>Actual</span>
          <strong>{total > 0 ? `${actual}%` : "No targets"}</strong>
        </div>
        <div
          className="curation-bar"
          role="img"
          aria-label={`Actual completion ${actual}%`}
        >
          <span style={{ width: `${actual}%` }} />
        </div>
      </div>
      <div>
        <div className="curation-completion-label">
          <span>Adjusted</span>
          <strong>{eligible > 0 ? `${adjusted}%` : "No eligible targets"}</strong>
        </div>
        <div
          className="curation-bar adjusted"
          role="img"
          aria-label={
            eligible > 0
              ? `Adjusted completion ${adjusted}%`
              : "Adjusted completion unavailable: no eligible targets"
          }
        >
          <span style={{ width: `${adjusted}%` }} />
        </div>
      </div>
    </div>
  );
}

export function CurationDetailPage() {
  const { curationId = "" } = useParams();
  const [params, setParams] = useSearchParams();
  const tab = (params.get("tab") as TabKey | null) ?? "all";
  const view = params.get("view") === "grid" ? "grid" : "table";
  const q = params.get("q") ?? "";
  const rankLte = params.get("rankLte") ?? "";
  const sort = params.get("sort") ?? "";
  const [search, setSearch] = useState(q);
  const [editing, setEditing] = useState(false);
  const [archiveOpen, setArchiveOpen] = useState(false);
  const [restoreOpen, setRestoreOpen] = useState(false);
  const [linkTarget, setLinkTarget] = useState<CurationEntry | null>(null);
  const [title, setTitle] = useState("");
  const [description, setDescription] = useState("");
  const [weight, setWeight] = useState("");
  const [scoringEnabled, setScoringEnabled] = useState(true);
  const [recheckNotice, setRecheckNotice] = useState<string | null>(null);
  const recheckTimerRef = useRef<number | null>(null);

  useEffect(
    () => () => {
      if (recheckTimerRef.current !== null) {
        window.clearTimeout(recheckTimerRef.current);
      }
    },
    [],
  );

  const detail = useApiResource(
    (signal) => getAdminCuration(curationId, signal),
    `curation:${curationId}`,
  );
  const entries = useApiResource(
    (signal) =>
      listAdminCurationEntries(
        curationId,
        {
          tab: tab === "all" ? undefined : tab,
          q: q || undefined,
          rankLte: rankLte ? Number(rankLte) : undefined,
          limit: 200,
          sort: sort || undefined,
        },
        signal,
      ),
    `curation-entries:${curationId}:${tab}:${q}:${rankLte}:${sort}`,
    { keepPreviousData: curationId },
  );
  const editions = useApiResource(
    (signal) => listAdminCurationEditions(curationId, signal),
    `curation-editions:${curationId}`,
  );
  const curation = detail.data;
  usePageTitle(curation ? `Curations · ${curation.title}` : "Curations");

  const update = useMutation(updateAdminCuration);
  const archive = useMutation(archiveAdminCuration);
  const restore = useMutation(restoreAdminCuration);
  const exportMutation = useMutation(exportAdminCuration);
  const activate = useMutation(activateAdminCurationEdition);
  const reconcileMutation = useMutation(() =>
    reconcileAdminCurations({ preview: false }),
  );

  if (!curation) {
    return (
      <AsyncBoundary
        status={detail.status}
        error={detail.error}
        data={curation}
        onRetry={detail.reload}
        forbiddenCapability="admin_catalog"
        loadingLabel="Loading Curation"
      >
        <p>Loading Curation.</p>
      </AsyncBoundary>
    );
  }

  const setParam = (name: string, value: string) => {
    const next = new URLSearchParams(params);
    if (value) next.set(name, value);
    else next.delete(name);
    setParams(next);
  };
  const clearFilters = () => {
    const next = new URLSearchParams(params);
    for (const key of ["q", "rankLte", "sort", "status", "tab", "tier"]) {
      next.delete(key);
    }
    setSearch("");
    setParams(next);
  };

  const reloadAll = () => {
    detail.reload();
    entries.reload();
    editions.reload();
  };

  const saveMetadata = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const result = await update.run(curation.id, {
      expectedRevision: curation.revision,
      title: title.trim() || undefined,
      description: description.trim() || null,
      weight: weight.trim() || undefined,
      scoringEnabled,
    });
    if (result) {
      setEditing(false);
      reloadAll();
    }
  };

  const columns: ReadonlyArray<Column<CurationEntry>> = [
    {
      key: "rank",
      header: "Rank",
      render: (entry) => (
        <span className={`curation-rank rank-${entry.rank ?? "none"}`}>
          {entryDisplayRank(entry)}
        </span>
      ),
    },
    {
      key: "release",
      header: "Release",
      render: (entry) => (
        <div className="curation-entry-title">
          {entry.releaseId ? (
            <ArtworkThumbnail ownerKind="release" ownerId={entry.releaseId} />
          ) : (
            <ArtworkPlaceholder />
          )}
          <div>
            <strong>
              {entry.releaseId ? (
                <Link to={`/library/releases/${entry.releaseId}`}>{entry.release}</Link>
              ) : (
                entry.release
              )}
            </strong>
            <div className="muted-block">
              {entry.artist}
              {entry.year ? ` · ${entry.year}` : ""}
            </div>
            {entry.referenceId ? (
              <Link to={`/library/curations/references/${entry.referenceId}`}>
                Reference evidence
              </Link>
            ) : null}
          </div>
        </div>
      ),
    },
    {
      key: "status",
      header: "Collection",
      render: (entry) => (
        <StatusPill
          tone={toneForStatus(entry.status)}
          label={collectionLabel(entry.status)}
        />
      ),
    },
    {
      key: "match",
      header: "Match",
      render: (entry) => (
        <div className="stack-xs">
          <div>
            {entry.releaseId
              ? "Linked"
              : entry.matchState === "confirmed" || entry.matchState === "auto_linked"
                ? "Not linked"
                : matchStateLabel(entry.matchState)}
          </div>
          {entry.targetCount > 1 ? (
            <div className="muted-block">{entry.targetCount} targets</div>
          ) : null}
          {entry.referenceId ? (
            <Button
              compact
              variant={entry.releaseId ? "secondary" : "primary"}
              icon={<IconLink size={13} />}
              onClick={() => setLinkTarget(entry)}
            >
              {entry.releaseId ? "Change link" : "Link Release"}
            </Button>
          ) : null}
        </div>
      ),
    },
    {
      key: "acclaim",
      header: "Acclaim",
      numeric: true,
      render: (entry) => (
        <div>
          <strong>{formatAcclaim(entry.score)}</strong>
          {entry.globalRank ? (
            <div className="muted-block">Global #{entry.globalRank}</div>
          ) : null}
        </div>
      ),
    },
    {
      key: "preference",
      header: "Wanted",
      render: (entry) => (
        <PreferenceToggle
          referenceId={entry.referenceId}
          preference={entry.preference}
          status={entry.status}
          onChanged={reloadAll}
        />
      ),
    },
  ];

  return (
    <>
      <PageHeader
        eyebrow="Library · Curations"
        title={curation.title}
        description={
          curation.description ??
          `${curation.ordering} list from ${curation.sourceName}.`
        }
        actions={
          <>
            <LinkButton to="/library/curations" icon={<IconArrowLeft size={15} />}>
              Back
            </LinkButton>
            <LinkButton
              to={`/library/artwork/curation/${curation.id}`}
              icon={<IconPhoto size={15} />}
            >
              Cover
            </LinkButton>
            <Button
              icon={<IconDownload size={15} />}
              pending={exportMutation.pending}
              onClick={() => {
                void (async () => {
                  const result = await exportMutation.run(curation.id);
                  if (result) downloadJson(`${curation.curationKey}.json`, result);
                })();
              }}
            >
              Export
            </Button>
            {curation.state === "archived" ? (
              <Button
                icon={<IconRestore size={15} />}
                onClick={() => setRestoreOpen(true)}
              >
                Restore
              </Button>
            ) : (
              <Button
                icon={<IconArchive size={15} />}
                onClick={() => setArchiveOpen(true)}
              >
                Archive
              </Button>
            )}
          </>
        }
      />
      <AsyncBoundary
        status={detail.status}
        error={detail.error}
        data={curation}
        onRetry={detail.reload}
        forbiddenCapability="admin_catalog"
        loadingLabel="Loading Curation"
      >
        <div className="curation-hero">
          <CurationMedia curationId={curation.id} />
          <div className="curation-summary">
            <div className="chips">
              <StatusPill
                tone={curation.state === "active" ? "success" : "neutral"}
                label={curation.state}
              />
              <span className="chip">{curation.ordering}</span>
              <span className="chip">{curation.sourceName}</span>
              <span className="chip">{curation.weight} weight</span>
              {!curation.scoringEnabled ? (
                <span className="chip">Scoring off</span>
              ) : null}
            </div>
            <CompletionBars curation={curation} />
            <div className="curation-stat-row">
              <div>
                <strong>{curation.targetCount}</strong>
                <span>targets</span>
              </div>
              <div>
                <strong>{curation.inLibrary}</strong>
                <span>in library</span>
              </div>
              <div>
                <strong>{curation.missing}</strong>
                <span>missing</span>
              </div>
              <div>
                <strong>{curation.wanted}</strong>
                <span>wanted</span>
              </div>
              <div>
                <strong>{curation.ignored}</strong>
                <span>ignored</span>
              </div>
              <div>
                <strong>{curation.partial}</strong>
                <span>partial</span>
              </div>
              <div>
                <strong>{curation.unresolved + curation.ambiguous}</strong>
                <span>in review</span>
              </div>
            </div>
            <div className="curation-actions">
              <Button
                compact
                icon={<IconEdit size={14} />}
                onClick={() => {
                  if (!editing) {
                    setTitle(curation.title);
                    setDescription(curation.description ?? "");
                    setWeight(curation.weight);
                    setScoringEnabled(curation.scoringEnabled);
                  }
                  setEditing(!editing);
                }}
              >
                {editing ? "Close metadata" : "Edit metadata & weight"}
              </Button>
              <Button
                compact
                icon={<IconRefresh size={14} />}
                pending={reconcileMutation.pending}
                onClick={() => {
                  setRecheckNotice(null);
                  if (recheckTimerRef.current !== null) {
                    window.clearTimeout(recheckTimerRef.current);
                    recheckTimerRef.current = null;
                  }
                  void (async () => {
                    const result = await reconcileMutation.run();
                    if (result) {
                      setRecheckNotice(
                        "Recheck started — checking missing releases against the catalog and aliases…",
                      );
                      reloadAll();
                      recheckTimerRef.current = window.setTimeout(() => {
                        recheckTimerRef.current = null;
                        reloadAll();
                        setRecheckNotice("Recheck complete.");
                      }, 1500);
                    }
                  })();
                }}
              >
                Recheck missing
              </Button>
              <LinkButton to={`/reports/acclaim?curationId=${curation.id}`}>
                Acclaim report
              </LinkButton>
              <LinkButton to={`/reports/curations`}>Extended reports</LinkButton>
            </div>
            {recheckNotice ? (
              <p role="status" className="muted-block">
                {recheckNotice}
              </p>
            ) : null}
            <MutationError
              error={reconcileMutation.error}
              title="Recheck did not start"
            />
            {editing ? (
              <form
                className="curation-metadata-form"
                onSubmit={(event) => void saveMetadata(event)}
              >
                <TextInput
                  label="Title"
                  value={title}
                  onChange={(event) => setTitle(event.currentTarget.value)}
                  maxLength={500}
                />
                <Textarea
                  label="Description"
                  value={description}
                  onChange={(event) => setDescription(event.currentTarget.value)}
                  autosize
                  minRows={2}
                />
                <TextInput
                  label="Weight"
                  value={weight}
                  onChange={(event) => setWeight(event.currentTarget.value)}
                  placeholder="1.0000"
                />
                <Checkbox
                  label="Scoring enabled"
                  checked={scoringEnabled}
                  onChange={(event) => setScoringEnabled(event.currentTarget.checked)}
                />
                <div className="dialog-actions">
                  <Button type="submit" variant="primary" pending={update.pending}>
                    Save metadata
                  </Button>
                </div>
                <MutationError
                  error={update.error}
                  title="Curation metadata not changed"
                />
              </form>
            ) : null}
          </div>
        </div>

        <Panel
          title="Releases"
          actions={
            <div className="curation-toolbar">
              <TextInput
                aria-label="Search releases in this Curation"
                placeholder="Search Artist or Release"
                value={search}
                onChange={(event) => setSearch(event.currentTarget.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter") setParam("q", search.trim());
                }}
                leftSection={<IconSearch size={14} />}
                size="xs"
              />
              <Button
                compact
                icon={<IconSearch size={14} />}
                onClick={() => setParam("q", search.trim())}
              >
                Search
              </Button>
              <NumberInput
                aria-label="Limit to the top ranks"
                label="Top"
                min={1}
                value={rankLte ? Number(rankLte) : ""}
                onChange={(value) =>
                  setParam(
                    "rankLte",
                    value === "" || value === undefined ? "" : String(value),
                  )
                }
                size="xs"
                w={88}
              />
              <Select
                aria-label="Sort releases"
                label="Sort"
                value={sort || (curation.ordering === "ranked" ? "rank" : "position")}
                onChange={(value) => setParam("sort", value ?? "")}
                data={[
                  { value: "rank", label: "Rank" },
                  { value: "position", label: "Position" },
                  { value: "score", label: "Acclaim" },
                  { value: "title", label: "Title" },
                ]}
                allowDeselect={false}
                size="xs"
                w={120}
              />
              <Button compact variant="secondary" onClick={clearFilters}>
                Clear filters
              </Button>
              <Button
                compact
                variant={view === "table" ? "primary" : "secondary"}
                icon={<IconTable size={14} />}
                onClick={() => setParam("view", "")}
              >
                Table
              </Button>
              <Button
                compact
                variant={view === "grid" ? "primary" : "secondary"}
                icon={<IconLayoutGrid size={14} />}
                onClick={() => setParam("view", "grid")}
              >
                Grid
              </Button>
            </div>
          }
        >
          <div className="tabs" role="tablist" aria-label="Curation release filters">
            {TABS.map((item, index) => {
              const count = entries.data?.counts[item.key] ?? 0;
              return (
                <button
                  key={item.key}
                  type="button"
                  role="tab"
                  aria-selected={tab === item.key}
                  tabIndex={tab === item.key ? 0 : -1}
                  className={`tab${tab === item.key ? " active" : ""}`}
                  onClick={() => setParam("tab", item.key)}
                  onKeyDown={(event) => {
                    if (event.key !== "ArrowRight" && event.key !== "ArrowLeft") return;
                    event.preventDefault();
                    const offset = event.key === "ArrowRight" ? 1 : -1;
                    const next = TABS[(index + offset + TABS.length) % TABS.length];
                    if (next) setParam("tab", next.key);
                  }}
                >
                  {item.label} <span className="tab-count">{count}</span>
                </button>
              );
            })}
          </div>
          <AsyncBoundary
            status={entries.status}
            error={entries.error}
            data={entries.data}
            onRetry={entries.reload}
            forbiddenCapability="admin_catalog"
            loadingLabel="Loading releases"
            isEmpty={entries.data?.entries.length === 0}
            emptyTitle="No matching releases"
            emptyBody="Try another tab or clear the search."
          >
            {entries.data ? (
              <>
                <div className="table-footer">
                  <span className="muted-block">
                    Showing {entries.data.entries.length} of {entries.data.total}{" "}
                    matching releases. Filters recount the tab totals before the
                    selected tab is applied.
                  </span>
                  <span className="muted-block">
                    Edition {entries.data.editionId.slice(0, 8)}
                  </span>
                </div>
                {view === "grid" ? (
                  <div className="curation-grid">
                    {entries.data.entries.map((entry) => (
                      <article key={entry.id} className="curation-card">
                        <div className="curation-card-cover">
                          {entry.releaseId ? (
                            <ArtworkThumbnail
                              ownerKind="release"
                              ownerId={entry.releaseId}
                              large
                            />
                          ) : (
                            <ArtworkPlaceholder large />
                          )}
                        </div>
                        <div className="curation-card-body">
                          <div className="curation-card-rank">
                            <span
                              className={`curation-rank rank-${entry.rank ?? "none"}`}
                            >
                              {entryDisplayRank(entry)}
                            </span>
                            <strong>{formatAcclaim(entry.score)}</strong>
                          </div>
                          <h3>
                            {entry.releaseId ? (
                              <Link to={`/library/releases/${entry.releaseId}`}>
                                {entry.release}
                              </Link>
                            ) : (
                              entry.release
                            )}
                          </h3>
                          <div className="muted-block">
                            {entry.artist}
                            {entry.year ? ` · ${entry.year}` : ""}
                          </div>
                          <StatusPill
                            tone={toneForStatus(entry.status)}
                            label={collectionLabel(entry.status)}
                          />
                          <div className="curation-card-actions">
                            {entry.status !== "in_library" ||
                            entry.preference !== "neutral" ? (
                              <PreferenceToggle
                                referenceId={entry.referenceId}
                                preference={entry.preference}
                                status={entry.status}
                                onChanged={reloadAll}
                              />
                            ) : null}
                            {entry.referenceId ? (
                              <>
                                <Button
                                  compact
                                  variant={entry.releaseId ? "secondary" : "primary"}
                                  icon={<IconLink size={13} />}
                                  onClick={() => setLinkTarget(entry)}
                                >
                                  {entry.releaseId ? "Change link" : "Link Release"}
                                </Button>
                                <Link
                                  to={`/library/curations/references/${entry.referenceId}`}
                                >
                                  Evidence
                                </Link>
                              </>
                            ) : null}
                          </div>
                        </div>
                      </article>
                    ))}
                  </div>
                ) : (
                  <DataTable
                    rows={entries.data.entries}
                    columns={columns}
                    rowKey={(row) => row.id}
                    caption={`Releases in ${curation.title}`}
                    rowLabel={(row) => `${row.artist} — ${row.release}`}
                    minWidth={900}
                  />
                )}
              </>
            ) : null}
          </AsyncBoundary>
        </Panel>

        <Panel title="Edition history" flush>
          <AsyncBoundary
            status={editions.status}
            error={editions.error}
            data={editions.data}
            onRetry={editions.reload}
            forbiddenCapability="admin_catalog"
            loadingLabel="Loading editions"
            isEmpty={editions.data?.length === 0}
            emptyTitle="No published editions"
          >
            {editions.data ? (
              <div className="table-scroll">
                <table>
                  <caption>Immutable editions</caption>
                  <thead>
                    <tr>
                      <th>Edition</th>
                      <th>Published</th>
                      <th>Entries</th>
                      <th>Targets</th>
                      <th>Partial</th>
                      <th>State</th>
                      <th>Action</th>
                    </tr>
                  </thead>
                  <tbody>
                    {editions.data.map((edition: CurationEdition) => (
                      <tr key={edition.id}>
                        <td>
                          <span className="mono-value">{edition.editionKey}</span>
                        </td>
                        <td>
                          {edition.publishedAt
                            ? formatDateTime(parseTimestamp(edition.publishedAt))
                            : "—"}
                        </td>
                        <td>{edition.entryCount}</td>
                        <td>{edition.targetCount}</td>
                        <td>{edition.isPartial ? "Yes" : "No"}</td>
                        <td>
                          {edition.active ? (
                            <StatusPill tone="success" label="Active" />
                          ) : (
                            <StatusPill tone="neutral" label="Historical" />
                          )}
                        </td>
                        <td>
                          {!edition.active ? (
                            <Button
                              compact
                              pending={activate.pending}
                              onClick={() => {
                                void (async () => {
                                  const result = await activate.run(
                                    curation.id,
                                    edition.id,
                                    { expectedRevision: curation.revision },
                                  );
                                  if (result) reloadAll();
                                })();
                              }}
                            >
                              Activate
                            </Button>
                          ) : (
                            "Current"
                          )}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
                <MutationError error={activate.error} title="Edition not activated" />
              </div>
            ) : null}
          </AsyncBoundary>
        </Panel>
      </AsyncBoundary>

      <ConfirmDialog
        opened={archiveOpen}
        title="Archive this Curation?"
        intro="Archiving keeps every edition, reference, preference and score history. It removes the Curation from active reporting and default acquisition queues."
        entity={{ label: "Curation", value: curation.title }}
        confirmLabel="Archive Curation"
        destructive
        pending={archive.pending}
        error={archive.error}
        onCancel={() => setArchiveOpen(false)}
        onConfirm={() => {
          void (async () => {
            const result = await archive.run(curation.id, {
              expectedRevision: curation.revision,
            });
            setArchiveOpen(false);
            if (result) reloadAll();
          })();
        }}
      />
      <ConfirmDialog
        opened={restoreOpen}
        title="Restore this Curation?"
        intro="Restoring re-enters the Curation into active reporting. Historical editions remain immutable."
        entity={{ label: "Curation", value: curation.title }}
        confirmLabel="Restore Curation"
        pending={restore.pending}
        error={restore.error}
        onCancel={() => setRestoreOpen(false)}
        onConfirm={() => {
          void (async () => {
            const result = await restore.run(curation.id, {
              expectedRevision: curation.revision,
            });
            setRestoreOpen(false);
            if (result) reloadAll();
          })();
        }}
      />
      <LinkCurationReleaseDialog
        opened={Boolean(linkTarget)}
        referenceId={linkTarget?.referenceId ?? null}
        referenceArtist={linkTarget?.artist ?? ""}
        referenceTitle={linkTarget?.release ?? ""}
        referenceYear={linkTarget?.year}
        currentReleaseId={linkTarget?.releaseId}
        onClose={() => setLinkTarget(null)}
        onLinked={reloadAll}
      />
    </>
  );
}
