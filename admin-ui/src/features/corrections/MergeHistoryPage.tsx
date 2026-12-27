import { useState } from "react";
import { Link } from "react-router";
import { IconAlertTriangle, IconRefresh } from "@tabler/icons-react";
import { getMerge, listMerges } from "../../api/endpoints";
import type { MergeJournalEntry } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useListNavigation } from "../../shared/useListNavigation";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import {
  PageHeader,
  Panel,
  Notice,
  KeyValueList,
  StatusPill,
} from "../../design-system/layout";
import {
  AsyncBoundary,
  EmptyState,
  ForbiddenState,
} from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { CursorFooter } from "../../design-system/Pagination";
import { Button, LinkButton } from "../../design-system/Button";
import { formatDateTime, formatCount } from "../../shared/format";

const COLUMNS: ReadonlyArray<Column<MergeJournalEntry>> = [
  {
    key: "source",
    header: "Source Track",
    render: (merge) => (
      <span>
        <span className="row-strong">{merge.fromTrackTitle}</span>
        <span className="cell-sub mono">{merge.fromTrackId}</span>
      </span>
    ),
  },
  {
    key: "survivor",
    header: "Surviving Track",
    render: (merge) => (
      <Link to={`/library/tracks/${merge.toTrackId}`} className="row-strong">
        {merge.toTrackTitle}
      </Link>
    ),
  },
  {
    key: "mergedAt",
    header: "Merged",
    render: (merge) => formatDateTime(merge.mergedAtMillis),
  },
  {
    key: "actor",
    header: "Actor",
    render: (merge) => merge.actor,
  },
  {
    key: "reversible",
    header: "Reversibility",
    render: (merge) =>
      merge.reversedAtMillis ? (
        <StatusPill tone="neutral" label="Reversed" />
      ) : merge.reversible ? (
        <StatusPill tone="warning" label="Reversible window" />
      ) : (
        <StatusPill tone="danger" label="Not reversible" />
      ),
  },
];

export function MergeHistoryPage() {
  usePageTitle("Corrections · Merge history");
  const navigation = useListNavigation();
  const capabilities = useCapabilities();
  const catalogDenied = capabilities.check("admin_catalog") === "denied";
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const merges = useApiResource(
    (signal) => listMerges(navigation.limit, navigation.cursor, signal),
    `merges:${navigation.limit}:${navigation.cursor ?? ""}`,
    { enabled: !catalogDenied, keepPreviousData: true },
  );
  const detail = useApiResource(
    (signal) => getMerge(selectedId ?? "", signal),
    `merge:${selectedId ?? "none"}`,
    { enabled: Boolean(selectedId) && !catalogDenied },
  );
  const rows = merges.data?.items ?? [];

  return (
    <>
      <PageHeader
        title="Merge history"
        eyebrow="Operator diagnosis"
        description="Recorded Track-identity merges with explicit reversibility. History is evidence; it is never presented as automatically reversible."
        actions={
          <>
            <LinkButton to="/corrections/merge">Merge Track</LinkButton>
            <LinkButton to="/corrections/split">Split merge</LinkButton>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={merges.reload}
              pending={merges.refreshing}
            >
              Refresh
            </Button>
          </>
        }
      />
      {catalogDenied ? (
        <ForbiddenState capability="admin_catalog" retry={merges.reload} />
      ) : (
        <div className="split">
          <Panel title="Journal" flush>
            <AsyncBoundary
              status={merges.status}
              error={merges.error}
              data={merges.data}
              onRetry={merges.reload}
              isEmpty={rows.length === 0 && merges.status === "ready"}
              emptyTitle="No merges recorded"
              emptyBody="A synthetic or real merge appears here after the server commits it."
              forbiddenCapability="admin_catalog"
              stale={merges.stale}
              updatedAt={merges.updatedAt}
            >
              <DataTable
                rows={rows}
                columns={COLUMNS}
                rowKey={(merge) => merge.id}
                caption="Applied Track merges in reverse chronological order"
                selectedKey={selectedId}
                onSelect={(merge) => setSelectedId(merge.id)}
                onOpen={(merge) => setSelectedId(merge.id)}
                minWidth={880}
                empty={<EmptyState title="No merges" />}
                footer={
                  <CursorFooter
                    pageSize={navigation.limit}
                    onPageSize={navigation.setLimit}
                    hasPrevious={navigation.hasPrevious}
                    hasNext={Boolean(merges.data?.nextCursor)}
                    onPrevious={navigation.previous}
                    onNext={() => {
                      const next = merges.data?.nextCursor;
                      if (next) navigation.next(next);
                    }}
                    busy={merges.refreshing}
                    shown={rows.length}
                    coverage="Reverse-chronological history, bounded to this page."
                  />
                }
              />
            </AsyncBoundary>
          </Panel>
          <div className="stack">
            <Panel title="Merge detail">
              {!selectedId ? (
                <p className="muted-block">Select a journal row to inspect it.</p>
              ) : (
                <AsyncBoundary
                  status={detail.status}
                  error={detail.error}
                  data={detail.data}
                  onRetry={detail.reload}
                  forbiddenCapability="admin_catalog"
                >
                  {detail.data ? (
                    <div className="stack-sm">
                      <KeyValueList
                        items={[
                          {
                            term: "Merge id",
                            value: <span className="mono-block">{detail.data.id}</span>,
                          },
                          {
                            term: "Source",
                            value: `${detail.data.fromTrackTitle} (${detail.data.fromTrackId})`,
                          },
                          {
                            term: "Surviving",
                            value: (
                              <Link to={`/library/tracks/${detail.data.toTrackId}`}>
                                {detail.data.toTrackTitle}
                              </Link>
                            ),
                          },
                          { term: "Actor", value: detail.data.actor },
                          { term: "Reason", value: detail.data.reason },
                          {
                            term: "Merged at",
                            value: formatDateTime(detail.data.mergedAtMillis),
                          },
                          {
                            term: "Moved references",
                            value: formatCount(detail.data.movedReferences),
                          },
                          {
                            term: "Dropped credits",
                            value: formatCount(detail.data.droppedCredits),
                          },
                          {
                            term: "Favorite records",
                            value: formatCount(detail.data.favoriteRecords),
                          },
                          {
                            term: "History summaries",
                            value: formatCount(detail.data.historySummaryRecords),
                          },
                          {
                            term: "Reversible",
                            value: detail.data.reversible
                              ? `Yes, within ${detail.data.reversalWindowDays} days of the merge`
                              : "No",
                          },
                          {
                            term: "Reversed",
                            value: detail.data.reversedAtMillis
                              ? `${formatDateTime(detail.data.reversedAtMillis)} by ${detail.data.reversedBy ?? "unknown"}`
                              : "Not reversed",
                          },
                          {
                            term: "Reversal reason",
                            value: detail.data.reversedReason ?? "—",
                          },
                        ]}
                      />
                      <p className="muted-block">
                        Moved references by kind:{" "}
                        {detail.data.referencesByKind
                          .map((item) => `${item.kind} (${item.count})`)
                          .join(" · ") || "none recorded"}
                      </p>
                      {detail.data.droppedFieldLocks.length > 0 ? (
                        <p className="muted-block">
                          Dropped field locks:{" "}
                          {detail.data.droppedFieldLocks.join(", ")}
                        </p>
                      ) : null}
                      {detail.data.droppedAssetLock ? (
                        <p className="muted-block">
                          A source asset lock was journaled and dropped.
                        </p>
                      ) : null}
                    </div>
                  ) : null}
                </AsyncBoundary>
              )}
            </Panel>
            <Notice
              tone="warning"
              icon={<IconAlertTriangle size={16} />}
              title="History, not a promise"
            >
              A merge journal records what happened. Only a supported split within the
              documented window can restore the source identity; older or already
              reversed history is shown as non-reversible.
            </Notice>
          </div>
        </div>
      )}
    </>
  );
}
