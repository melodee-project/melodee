import { useState } from "react";
import { Link, useSearchParams } from "react-router";
import { Select, TextInput } from "@mantine/core";
import {
  IconFileImport,
  IconFilter,
  IconSearch,
  IconUpload,
} from "@tabler/icons-react";
import { listAdminCurations } from "../../api/endpoints";
import type { Curation } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import { formatDateTime, parseTimestamp } from "../../shared/format";
import { PageHeader, Panel, StatusPill } from "../../design-system/layout";
import { AsyncBoundary } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";
import { DataTable, type Column } from "../../design-system/DataTable";
import { ArtworkThumbnail } from "../catalog/ArtworkThumbnail";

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
  );

  const columns: ReadonlyArray<Column<Curation>> = [
    {
      key: "title",
      header: "Curation",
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
      render: (curation) => curation.sourceName,
    },
    {
      key: "state",
      header: "State",
      render: (curation) => (
        <StatusPill tone={toneFor(curation.state)} label={curation.state} />
      ),
    },
    {
      key: "completion",
      header: "Completion",
      numeric: true,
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
      render: (curation) => curation.wanted,
    },
    {
      key: "updated",
      header: "Updated",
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
            <LinkButton to="/library/curations/sources">Sources</LinkButton>
            <LinkButton to="/library/curations/reviews">
              Missing &amp; Wanted
            </LinkButton>
            <LinkButton to="/reports/curations">Reports</LinkButton>
          </>
        }
      />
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
              rows={curations.data}
              columns={columns}
              rowKey={(row) => row.id}
              caption="Curations"
              rowLabel={(row) => row.title}
            />
          </Panel>
        ) : null}
      </AsyncBoundary>
    </>
  );
}
