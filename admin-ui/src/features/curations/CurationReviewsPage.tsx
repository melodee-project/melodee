import { useState } from "react";
import { Link } from "react-router";
import { Checkbox } from "@mantine/core";
import { IconArrowLeft, IconSearch } from "@tabler/icons-react";
import { getAdminCurationMissingReport } from "../../api/endpoints";
import type { CurationMissingRow } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import { PageHeader, Panel, StatusPill } from "../../design-system/layout";
import { AsyncBoundary } from "../../design-system/AsyncBoundary";
import { LinkButton } from "../../design-system/Button";
import { DataTable, type Column } from "../../design-system/DataTable";
import { formatAcclaimMicros } from "./curationFormat";

export function CurationReviewsPage() {
  usePageTitle("Curations · Missing & Wanted");
  const [wantedOnly, setWantedOnly] = useState(false);
  const [includeIgnored, setIncludeIgnored] = useState(false);
  const missing = useApiResource(
    (signal) =>
      getAdminCurationMissingReport({ minCurations: 1, includeIgnored }, signal),
    `curation-match-review:${includeIgnored}`,
  );
  const rows = (missing.data?.rows ?? []).filter(
    (row) => !wantedOnly || row.preference === "wanted",
  );
  const columns: ReadonlyArray<Column<CurationMissingRow>> = [
    {
      key: "release",
      header: "Reference",
      render: (row) => (
        <div>
          <Link to={`/library/curations/references/${row.referenceId}`}>
            <strong>{row.release}</strong>
          </Link>
          <div className="muted-block">
            {row.artist}
            {row.year ? ` · ${row.year}` : ""}
          </div>
        </div>
      ),
    },
    {
      key: "appearances",
      header: "Curations",
      numeric: true,
      render: (row) => row.curationCount,
    },
    {
      key: "rank",
      header: "Best rank",
      numeric: true,
      render: (row) => (row.bestRank ? `#${row.bestRank}` : "—"),
    },
    {
      key: "acclaim",
      header: "Acclaim",
      numeric: true,
      render: (row) => formatAcclaimMicros(row.scoreMicros),
    },
    {
      key: "preference",
      header: "Preference",
      render: (row) => (
        <StatusPill
          tone={
            row.preference === "wanted"
              ? "primary"
              : row.preference === "ignored"
                ? "neutral"
                : "info"
          }
          label={row.preference}
        />
      ),
    },
  ];
  return (
    <>
      <PageHeader
        eyebrow="Library · Curations"
        title="Missing & Wanted"
        description="One row per distinct missing reference. Open a reference for matching evidence, merge/split and explicit preference decisions. No catalog row is fabricated for an unowned reference."
        actions={
          <LinkButton to="/library/curations" icon={<IconArrowLeft size={15} />}>
            Curations
          </LinkButton>
        }
      />
      <Panel title="References requiring a decision" icon={<IconSearch size={16} />}>
        <div className="curation-toolbar" style={{ marginBottom: 12 }}>
          <Checkbox
            label="Only Wanted"
            checked={wantedOnly}
            onChange={(event) => setWantedOnly(event.currentTarget.checked)}
          />
          <Checkbox
            label="Include ignored references"
            checked={includeIgnored}
            onChange={(event) => setIncludeIgnored(event.currentTarget.checked)}
          />
        </div>
        <p className="muted-block">
          Open a reference to inspect its memberships, evidence and merge/split history.
          The consolidated list includes confirmed missing references; uncertain
          identities remain separate in their Curation's Match column.
        </p>
        <AsyncBoundary
          status={missing.status}
          error={missing.error}
          data={missing.data}
          onRetry={missing.reload}
          forbiddenCapability="admin_catalog"
          loadingLabel="Loading match review"
          isEmpty={rows.length === 0}
          emptyTitle="No outstanding references"
          emptyBody="Every confirmed target has a current collection status, or the selected preference filter matches nothing."
        >
          {missing.data ? (
            <DataTable
              rows={rows}
              columns={columns}
              rowKey={(row) => row.referenceId}
              caption="References requiring acquisition or review"
              rowLabel={(row) => `${row.artist} — ${row.release}`}
            />
          ) : null}
        </AsyncBoundary>
      </Panel>
    </>
  );
}
