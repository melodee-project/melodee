import { useState } from "react";
import { NavLink, useNavigate } from "react-router";
import { useDebouncedValue } from "@mantine/hooks";
import { IconRefresh, IconSearch, IconShieldCheck } from "@tabler/icons-react";
import { getReview, listReviews } from "../../api/endpoints";
import type { ReviewDetail } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useListNavigation } from "../../shared/useListNavigation";
import { usePageTitle } from "../../shared/usePageTitle";
import { humanizeToken } from "../../shared/format";
import { PageHeader, Panel, StatusPill } from "../../design-system/layout";
import { AsyncBoundary, EmptyState } from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { CursorFooter } from "../../design-system/Pagination";
import { Button, LinkButton } from "../../design-system/Button";
import { reviewStatus } from "../../shared/status";

type ReviewRow = {
  id: string;
  operationId: string;
  generation: number;
  subject: string;
  reasonCode: string;
  missingFields: string[];
  state: string;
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
    key: "id",
    header: "Review id",
    render: (review) => <span className="id-cell">{review.id}</span>,
  },
];

export function ReviewsPage() {
  usePageTitle("Catalog Corrections · Reviews");
  const navigate = useNavigate();
  const navigation = useListNavigation(50);
  const [filter, setFilter] = useState("");
  const [debounced] = useDebouncedValue(filter, 300);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const reviews = useApiResource(
    (signal) => listReviews(navigation.limit, navigation.cursor, signal),
    `reviews:${navigation.limit}:${navigation.cursor ?? ""}`,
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
  const detail = useApiResource(
    (signal) => getReview(selectedId ?? "", signal),
    `review-detail:${selectedId ?? "none"}`,
    { enabled: Boolean(selectedId) },
  );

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
          Current-page filter · list endpoint publishes no filter parameters
        </span>
      </div>

      <div className="split">
        <Panel title="Review queue" icon={<IconShieldCheck size={17} />} flush>
          <AsyncBoundary
            status={reviews.status}
            error={reviews.error}
            data={reviews.data}
            onRetry={reviews.reload}
            isEmpty={
              (reviews.data?.items.length ?? 0) === 0 && reviews.status === "ready"
            }
            emptyTitle="No review cases"
            emptyBody="The API returned no ingestion review cases. This is a genuine empty result, not a permission failure."
            loadingLabel="Loading review cases"
            forbiddenCapability="admin_catalog"
            stale={reviews.stale}
            updatedAt={reviews.updatedAt}
          >
            <DataTable
              rows={rows}
              columns={COLUMNS}
              rowKey={(review) => review.id}
              caption="Ingestion review cases returned by the cursor page"
              selectedKey={selectedId}
              onSelect={(review) => setSelectedId(review.id)}
              onOpen={(review) => navigate(`/corrections/reviews/${review.id}`)}
              minWidth={900}
              empty={
                <EmptyState
                  title="No review matches the filter"
                  actions={<Button onClick={() => setFilter("")}>Clear filter</Button>}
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
                  coverage="Cursor page; no total is returned"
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
              Select a review to inspect its evidence summary. Resolution happens on the
              review detail page.
            </div>
          )}
        </Panel>
      </div>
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
