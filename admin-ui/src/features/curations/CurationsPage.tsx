import { useEffect, useMemo, useRef, useState } from "react";
import { Link, useSearchParams } from "react-router";
import { Select, TextInput } from "@mantine/core";
import {
  IconFileImport,
  IconFilter,
  IconRefresh,
  IconSearch,
  IconUpload,
} from "@tabler/icons-react";
import { listAdminCurations, reconcileAdminCurations } from "../../api/endpoints";
import type { Curation } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { usePageTitle } from "../../shared/usePageTitle";
import { formatDateTime, parseTimestamp } from "../../shared/format";
import { PageHeader, Panel, StatusPill } from "../../design-system/layout";
import { AsyncBoundary, MutationError } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";
import {
  DataTable,
  type Column,
  type SortDirection,
} from "../../design-system/DataTable";
import { ArtworkThumbnail } from "../catalog/ArtworkThumbnail";

type CurationSortKey =
  "title" | "source" | "state" | "completion" | "wanted" | "updated";

const STATE_OPTIONS = [
  { value: "all", label: "All states" },
  { value: "active", label: "Active" },
  { value: "draft", label: "Draft" },
  { value: "archived", label: "Archived" },
];

function toneFor(state: string): "success" | "warning" | "neutral" {
  if (state === "active") return "success";
  if (state === "draft") return "warning";
  return "neutral";
}

export function CurationsPage() {
  usePageTitle("Curations");
  const [params, setParams] = useSearchParams();
  const [query, setQuery] = useState(params.get("q") ?? "");
  const stateFilter = params.get("state") ?? "all";
  const [sortKey, setSortKey] = useState<CurationSortKey | null>(null);
  const [sortDirection, setSortDirection] = useState<SortDirection>("asc");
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

  const curations = useApiResource(
    (signal) =>
      listAdminCurations(
        {
          q: params.get("q") ?? undefined,
          state: stateFilter === "all" ? undefined : stateFilter,
        },
        signal,
      ),
    `curations:${params.get("q") ?? ""}:${stateFilter}`,
    { keepPreviousData: true },
  );
  const reconcileMutation = useMutation(() =>
    reconcileAdminCurations({ preview: false }),
  );
  const missingCurationsCount = (curations.data ?? []).filter(
    (curation) => curation.state === "active" && curation.missing > 0,
  ).length;

  const handleSort = (key: string) => {
    const nextKey = key as CurationSortKey;
    if (sortKey === nextKey) {
      setSortDirection((prev) => (prev === "asc" ? "desc" : "asc"));
    } else {
      setSortKey(nextKey);
      setSortDirection(
        nextKey === "completion" || nextKey === "wanted" || nextKey === "updated"
          ? "desc"
          : "asc",
      );
    }
  };

  const sortedCurations = useMemo(() => {
    const rows = curations.data ?? [];
    if (sortKey === null) return rows;
    const copy = [...rows];
    const dir = sortDirection === "asc" ? 1 : -1;
    copy.sort((a, b) => {
      if (sortKey === "title") {
        return a.title.localeCompare(b.title) * dir;
      }
      if (sortKey === "source") {
        const diff = a.sourceName.localeCompare(b.sourceName);
        if (diff !== 0) return diff * dir;
        return a.title.localeCompare(b.title);
      }
      if (sortKey === "state") {
        const diff = a.state.localeCompare(b.state);
        if (diff !== 0) return diff * dir;
        return a.title.localeCompare(b.title);
      }
      if (sortKey === "completion") {
        const ratioA = a.targetCount > 0 ? a.inLibrary / a.targetCount : 0;
        const ratioB = b.targetCount > 0 ? b.inLibrary / b.targetCount : 0;
        const ratioDiff = ratioA - ratioB;
        if (ratioDiff !== 0) return ratioDiff * dir;
        const inLibDiff = a.inLibrary - b.inLibrary;
        if (inLibDiff !== 0) return inLibDiff * dir;
        const targetDiff = a.targetCount - b.targetCount;
        if (targetDiff !== 0) return targetDiff * dir;
        return a.title.localeCompare(b.title);
      }
      if (sortKey === "wanted") {
        const diff = a.wanted - b.wanted;
        if (diff !== 0) return diff * dir;
        return a.title.localeCompare(b.title);
      }
      const timeDiff =
        (parseTimestamp(a.updatedAt) ?? 0) - (parseTimestamp(b.updatedAt) ?? 0);
      if (timeDiff !== 0) return timeDiff * dir;
      return a.title.localeCompare(b.title);
    });
    return copy;
  }, [curations.data, sortKey, sortDirection]);

  const columns: ReadonlyArray<Column<Curation>> = [
    {
      key: "title",
      header: "Curation",
      sortable: true,
      render: (curation) => (
        <div className="curation-list-title">
          <ArtworkThumbnail ownerKind="curation" ownerId={curation.id} />
          <div>
            <Link to={`/library/curations/${curation.id}`}>
              <strong>{curation.title}</strong>
            </Link>
            <div className="muted-block">
              {curation.ordering} · {curation.weight} weight
            </div>
          </div>
        </div>
      ),
    },
    {
      key: "source",
      header: "Source",
      sortable: true,
      render: (curation) => curation.sourceName,
    },
    {
      key: "state",
      header: "State",
      sortable: true,
      render: (curation) => (
        <StatusPill tone={toneFor(curation.state)} label={curation.state} />
      ),
    },
    {
      key: "completion",
      header: "Completion",
      numeric: true,
      sortable: true,
      render: (curation) => (
        <span>
          {curation.inLibrary} / {curation.targetCount}
          {curation.missing > 0 ? (
            <span className="muted-block"> · {curation.missing} missing</span>
          ) : null}
        </span>
      ),
    },
    {
      key: "wanted",
      header: "Wanted",
      numeric: true,
      sortable: true,
      render: (curation) => curation.wanted,
    },
    {
      key: "updated",
      header: "Updated",
      sortable: true,
      render: (curation) =>
        curation.updatedAt ? formatDateTime(parseTimestamp(curation.updatedAt)) : "—",
    },
  ];

  const submit = (event: React.FormEvent) => {
    event.preventDefault();
    const next = new URLSearchParams();
    if (query.trim()) next.set("q", query.trim());
    if (stateFilter !== "all") next.set("state", stateFilter);
    setParams(next);
  };

  return (
    <>
      <PageHeader
        title="Curations"
        description="Ranked and tiered Release lists from editorial, award, community and personal sources. Import, review matching, and manage immutable editions."
        actions={
          <>
            <LinkButton
              to="/library/curations/import"
              variant="primary"
              icon={<IconUpload size={15} />}
            >
              Import
            </LinkButton>
            <Button
              icon={<IconRefresh size={15} />}
              pending={reconcileMutation.pending}
              disabled={missingCurationsCount === 0}
              onClick={() => {
                setRecheckNotice(null);
                if (recheckTimerRef.current !== null) {
                  window.clearTimeout(recheckTimerRef.current);
                  recheckTimerRef.current = null;
                }
                const targetCount = missingCurationsCount;
                void (async () => {
                  const result = await reconcileMutation.run();
                  if (result) {
                    setRecheckNotice(
                      `Recheck started for ${targetCount} curation${targetCount === 1 ? "" : "s"} with missing releases…`,
                    );
                    curations.reload();
                    recheckTimerRef.current = window.setTimeout(() => {
                      recheckTimerRef.current = null;
                      curations.reload();
                      setRecheckNotice("Recheck complete.");
                    }, 1500);
                  }
                })();
              }}
            >
              Recheck missing
            </Button>
            <LinkButton to="/library/curations/sources">Sources</LinkButton>
            <LinkButton to="/library/curations/reviews">
              Missing &amp; Wanted
            </LinkButton>
            <LinkButton to="/reports/curations">Reports</LinkButton>
          </>
        }
      />
      {recheckNotice ? (
        <p role="status" className="muted-block">
          {recheckNotice}
        </p>
      ) : null}
      <MutationError error={reconcileMutation.error} title="Recheck did not start" />
      <Panel title="Find Curations" icon={<IconFilter size={16} />}>
        <form className="curation-filter" onSubmit={submit} role="search">
          <TextInput
            label="Search"
            placeholder="Title or source"
            value={query}
            onChange={(event) => setQuery(event.currentTarget.value)}
            leftSection={<IconSearch size={15} />}
            maxLength={200}
          />
          <Select
            label="State"
            value={stateFilter}
            data={STATE_OPTIONS}
            onChange={(value) => {
              const next = new URLSearchParams(params);
              if (!value || value === "all") next.delete("state");
              else next.set("state", value);
              setParams(next);
            }}
            allowDeselect={false}
          />
          <div className="curation-filter-submit">
            <Button type="submit" variant="primary" icon={<IconSearch size={15} />}>
              Apply
            </Button>
          </div>
        </form>
      </Panel>
      <AsyncBoundary
        status={curations.status}
        error={curations.error}
        data={curations.data}
        onRetry={curations.reload}
        forbiddenCapability="admin_catalog"
        stale={curations.stale}
        updatedAt={curations.updatedAt}
        loadingLabel="Loading Curations"
        isEmpty={curations.data?.length === 0}
        emptyTitle="No Curations yet"
        emptyBody="Import a public list or paste a reviewed selection to create the first Curation."
        emptyActions={
          <LinkButton
            to="/library/curations/import"
            variant="primary"
            icon={<IconFileImport size={15} />}
          >
            Import a Curation
          </LinkButton>
        }
      >
        {curations.data ? (
          <Panel title="Curations" flush>
            <DataTable
              rows={sortedCurations}
              columns={columns}
              rowKey={(row) => row.id}
              caption="Curations"
              rowLabel={(row) => row.title}
              sortKey={sortKey}
              sortDirection={sortDirection}
              onSort={handleSort}
            />
          </Panel>
        ) : null}
      </AsyncBoundary>
    </>
  );
}
