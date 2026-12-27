import { useState } from "react";
import { NavLink, useNavigate } from "react-router";
import { useDebouncedValue } from "@mantine/hooks";
import { IconRefresh, IconSearch, IconShieldCheck } from "@tabler/icons-react";
import { bulkDeleteReviews, getReview, listReviews } from "../../api/endpoints";
import type { ReviewDetail } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useListNavigation } from "../../shared/useListNavigation";
import { usePageTitle } from "../../shared/usePageTitle";
import { formatCount, humanizeToken, shortId } from "../../shared/format";
import { PageHeader, Panel, StatusPill } from "../../design-system/layout";
import { AsyncBoundary, EmptyState } from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { CursorFooter } from "../../design-system/Pagination";
import { Button, LinkButton } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import { useMutation } from "../../shared/useMutation";
import { useToast } from "../../design-system/Toast";
import { reviewStatus } from "../../shared/status";

type ReviewRow = {
  id: string;
  operationId: string;
  generation: number;
  subject: string;
  reasonCode: string;
  missingFields: string[];
  state: string;
  trackId?: string;
  releaseId?: string;
};

const COLUMNS: ReadonlyArray<Column<ReviewRow>> = [
  {
    key: "subject",
    header: "Subject",
    render: (review) => (
      <NavLink to={`/corrections/reviews/${review.id}`} className="row-strong">
        {review.subject}
      </NavLink>
    ),
  },
  {
    key: "reason",
    header: "Reason",
    render: (review) => <span className="mono">{review.reasonCode}</span>,
  },
  {
    key: "missing",
    header: "Missing fields",
    render: (review) =>
      review.missingFields.length > 0 ? review.missingFields.join(", ") : "None",
  },
  {
    key: "generation",
    header: "Generation",
    numeric: true,
    render: (review) => review.generation,
  },
  {
    key: "state",
    header: "State",
    render: (review) => {
      const status = reviewStatus(review.state);
      return (
        <StatusPill tone={status.tone} label={status.label} tooltip={status.tooltip} />
      );
    },
  },
  {
    key: "track",
    header: "Linked track",
    render: (review) =>
      review.trackId ? (
        <span className="id-cell" title={review.trackId}>
          {shortId(review.trackId)}
          {review.releaseId ? (
            <span className="row-sub">Release {shortId(review.releaseId)}</span>
          ) : null}
        </span>
      ) : (
        <span className="subtle">Not linked</span>
      ),
  },
  {
    key: "id",
    header: "Review id",
    render: (review) => <span className="id-cell">{review.id}</span>,
  },
];

export function ReviewsPage() {
  usePageTitle("Catalog Corrections · Reviews");
  const navigate = useNavigate();
  const navigation = useListNavigation();
  const [filter, setFilter] = useState("");
  const [debounced] = useDebouncedValue(filter, 300);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [selectedIds, setSelectedIds] = useState<ReadonlySet<string>>(
    () => new Set<string>(),
  );
  const [confirmingDelete, setConfirmingDelete] = useState(false);
  const { notify } = useToast();
  const remove = useMutation((ids: string[]) => bulkDeleteReviews(ids, true));
  const reviews = useApiResource(
    (signal) => listReviews(navigation.limit, navigation.cursor, signal),
    `reviews:${navigation.limit}:${navigation.cursor ?? ""}`,
    { keepPreviousData: true },
  );
  const rows = (reviews.data?.items ?? []).filter((review) =>
    debounced
      ? `${review.subject} ${review.reasonCode} ${review.state}`
          .toLowerCase()
          .includes(debounced.toLowerCase())
      : true,
  );
  const selected =
    (reviews.data?.items ?? []).find((review) => review.id === selectedId) ?? null;
  const reasonCounts = reviews.data?.reasonCounts ?? [];
  const openTotal = reviews.data?.openTotal ?? 0;
  const detail = useApiResource(
    (signal) => getReview(selectedId ?? "", signal),
    `review-detail:${selectedId ?? "none"}`,
    { enabled: Boolean(selectedId) },
  );

  const toggleRow = (review: ReviewRow, checked: boolean) => {
    setSelectedIds((current) => {
      const next = new Set(current);
      if (checked) next.add(review.id);
      else next.delete(review.id);
      return next;
    });
  };
  const toggleAll = (checked: boolean) => {
    setSelectedIds(checked ? new Set(rows.map((review) => review.id)) : new Set());
  };
  const deleteSelected = async () => {
    const ids = [...selectedIds];
    if (ids.length === 0) return;
    const result = await remove.run(ids);
    if (!result) return;
    const incomplete = result.releasesMarkedIncomplete.length;
    notify({
      tone: "success",
      title: `Removed ${formatCount(result.queueItemsRemoved)} queue item(s)`,
      message: [
        result.tracksDeleted > 0
          ? `${formatCount(result.tracksDeleted)} linked track(s) deleted.`
          : "No linked track was deleted.",
        incomplete > 0
          ? `${formatCount(incomplete)} release(s) now report as incomplete.`
          : null,
      ]
        .filter(Boolean)
        .join(" "),
    });
    setSelectedIds(new Set());
    if (selectedId && ids.includes(selectedId)) setSelectedId(null);
    setConfirmingDelete(false);
    reviews.reload();
  };

  return (
    <>
      <PageHeader
        title="Catalog Corrections"
        description="Review ingest decisions and resolve catalog quality issues. Evidence is immutable; every resolution is deliberate and audited."
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={reviews.reload}
              pending={reviews.refreshing}
            >
              Refresh
            </Button>
            <LinkButton to="/reports/quality">Quality report</LinkButton>
            <LinkButton to="/corrections/transfer">Correction transfer</LinkButton>
          </>
        }
      />
      <div className="toolbar">
        <label className="local-filter">
          <IconSearch size={15} aria-hidden="true" />
          <span className="visually-hidden">Filter reviews on this page</span>
          <input
            value={filter}
            onChange={(event) => setFilter(event.target.value)}
            placeholder="Filter this page by subject, reason or state"
            aria-label="Filter reviews on this page"
          />
        </label>
        <span className="filter-count">
          {rows.length} of {reviews.data?.items.length ?? 0} loaded rows
        </span>
        <span className="chip">
          Page-only filter · affects loaded rows, not the queue-wide breakdown
        </span>
      </div>

      <div className="stack">
        <Panel
          title="Open review reasons"
          icon={<IconShieldCheck size={17} />}
          actions={
            <span className="chip">All open cases · independent of this page</span>
          }
        >
          {!reviews.data ? (
            <p className="muted-block">
              {reviews.status === "loading"
                ? "Loading queue-wide reason counts."
                : "Queue-wide reason counts are unavailable."}
            </p>
          ) : reasonCounts.length === 0 ? (
            <p className="muted-block">No open review cases in the queue.</p>
          ) : (
            <div className="table-scroll">
              <table>
                <caption>Open review cases by reason across the whole queue</caption>
                <thead>
                  <tr>
                    <th scope="col">Reason</th>
                    <th scope="col" className="numeric">
                      Open cases
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {reasonCounts.map((reason) => (
                    <tr key={reason.reasonCode}>
                      <th scope="row">
                        {humanizeToken(reason.reasonCode)}{" "}
                        <span className="mono">{reason.reasonCode}</span>
                      </th>
                      <td className="numeric">{formatCount(reason.count)}</td>
                    </tr>
                  ))}
                </tbody>
                <tfoot>
                  <tr>
                    <th scope="row">All open reviews</th>
                    <td className="numeric">{formatCount(openTotal)}</td>
                  </tr>
                </tfoot>
              </table>
            </div>
          )}
        </Panel>

        <div className="split">
          <Panel
            title="Review queue"
            icon={<IconShieldCheck size={17} />}
            flush
            actions={
              selectedIds.size > 0 ? (
                <Button variant="danger" onClick={() => setConfirmingDelete(true)}>
                  Delete selected ({formatCount(selectedIds.size)})
                </Button>
              ) : (
                <span className="hint">Select rows to delete queue items</span>
              )
            }
          >
            <AsyncBoundary
              status={reviews.status}
              error={reviews.error}
              data={reviews.data}
              onRetry={reviews.reload}
              isEmpty={
                (reviews.data?.items.length ?? 0) === 0 && reviews.status === "ready"
              }
              emptyTitle="No review cases"
              emptyBody="No ingestion review cases found. This is a genuine empty result, not a permission failure."
              loadingLabel="Loading review cases"
              forbiddenCapability="admin_catalog"
              stale={reviews.stale}
              updatedAt={reviews.updatedAt}
            >
              <DataTable
                rows={rows}
                columns={COLUMNS}
                rowKey={(review) => review.id}
                caption="Ingestion review cases on this page"
                selectedKey={selectedId}
                onSelect={(review) => setSelectedId(review.id)}
                selectable
                selectedKeys={selectedIds}
                onToggleRow={toggleRow}
                onToggleAll={toggleAll}
                onOpen={(review) => navigate(`/corrections/reviews/${review.id}`)}
                minWidth={900}
                empty={
                  <EmptyState
                    title="No review matches the filter"
                    actions={
                      <Button onClick={() => setFilter("")}>Clear filter</Button>
                    }
                  >
                    The filter applies to the loaded page only.
                  </EmptyState>
                }
                footer={
                  <CursorFooter
                    pageSize={navigation.limit}
                    onPageSize={navigation.setLimit}
                    hasPrevious={navigation.hasPrevious}
                    hasNext={Boolean(reviews.data?.nextCursor)}
                    onPrevious={navigation.previous}
                    onNext={() => {
                      const next = reviews.data?.nextCursor;
                      if (next) navigation.next(next);
                    }}
                    busy={reviews.refreshing}
                    shown={reviews.data?.items.length ?? 0}
                    coverage="Cursor page; the open total is queue-wide"
                  />
                }
              />
            </AsyncBoundary>
          </Panel>

          <Panel title="Review inspector" className="inspector">
            {selected ? (
              <>
                <div className="detail-hero">
                  <div>
                    <h2>{selected.subject}</h2>
                    <div className="hero-meta">
                      <span className="mono">{selected.reasonCode}</span>
                      <StatusPill {...reviewStatus(selected.state)} />
                    </div>
                  </div>
                </div>
                <AsyncBoundary
                  status={detail.status}
                  error={detail.error}
                  data={detail.data}
                  onRetry={detail.reload}
                >
                  {detail.data ? <ReviewSummary detail={detail.data} /> : null}
                </AsyncBoundary>
                <div className="inspector-actions">
                  <LinkButton
                    to={`/corrections/reviews/${selected.id}`}
                    variant="primary"
                  >
                    Open Review
                  </LinkButton>
                </div>
              </>
            ) : (
              <div className="inspector-empty">
                Select a review to inspect its evidence summary. Resolution happens on
                the review detail page.
              </div>
            )}
          </Panel>
        </div>
      </div>
      <ConfirmDialog
        opened={confirmingDelete}
        title="Delete the selected review cases?"
        intro={`${formatCount(selectedIds.size)} open case(s) will leave the queue.`}
        consequence="Each linked canonical track is deleted with the same explicit cascade as a catalog track deletion; its release memberships are removed, and a release with a recorded source observation then reports as incomplete. The remainder of the queue item is retained as rejected evidence with an audit entry."
        confirmLabel={`Delete ${formatCount(selectedIds.size)} item(s)`}
        destructive
        pending={remove.pending}
        error={remove.error}
        onCancel={() => setConfirmingDelete(false)}
        onConfirm={() => void deleteSelected()}
      />
    </>
  );
}

function ReviewSummary({ detail }: { detail: ReviewDetail }) {
  return (
    <dl className="kv">
      <dt>Operation</dt>
      <dd className="mono-value">{detail.operationId}</dd>
      <dt>Namespace</dt>
      <dd>{detail.namespace}</dd>
      <dt>Reason</dt>
      <dd className="mono">{detail.reasonCode}</dd>
      <dt>Missing fields</dt>
      <dd>
        {detail.missingFields.length > 0 ? detail.missingFields.join(", ") : "None"}
      </dd>
      <dt>Evidence</dt>
      <dd>{detail.evidence.length} item(s)</dd>
      <dt>Available actions</dt>
      <dd>
        {detail.availableActions.length > 0
          ? detail.availableActions.map(humanizeToken).join(", ")
          : "None"}
      </dd>
    </dl>
  );
}
