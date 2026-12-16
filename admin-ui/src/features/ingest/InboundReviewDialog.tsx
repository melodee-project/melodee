import { Modal } from "@mantine/core";
import { IconRefresh, IconShieldCheck } from "@tabler/icons-react";
import { NavLink } from "react-router";
import { browseInboundReviews } from "../../api/endpoints";
import type { InboundReviewSummary } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { AsyncBoundary, MutationError } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";
import { DataTable, type Column } from "../../design-system/DataTable";
import { KeyValueList, Notice, Panel, StatusPill } from "../../design-system/layout";
import { formatCount, formatDateTime } from "../../shared/format";
import { jobStatus } from "../../shared/status";
import { reviewReasonDescription, reviewReasonLabel } from "./reviewReasons";

type ReviewItem = NonNullable<InboundReviewSummary["reviews"]>[number];

const REVIEW_COLUMNS: ReadonlyArray<Column<ReviewItem>> = [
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
    key: "source",
    header: "Source",
    render: (review) => <span className="mono-block">{review.sourcePath}</span>,
  },
  {
    key: "reason",
    header: "Reason",
    render: (review) => (
      <span>
        <strong>{reviewReasonLabel(review.reasonCode)}</strong>
        <span className="mono-block">{review.reasonCode}</span>
      </span>
    ),
  },
  {
    key: "missing",
    header: "Missing fields",
    render: (review) =>
      review.missingFields.length > 0 ? review.missingFields.join(", ") : "None",
  },
  {
    key: "created",
    header: "Created",
    render: (review) => formatDateTime(review.createdAtMs),
  },
  {
    key: "open",
    header: "Evidence",
    render: (review) => (
      <NavLink to={`/corrections/reviews/${review.id}`} className="btn-link">
        Open review
      </NavLink>
    ),
  },
];

function scanCount(value: number | null | undefined): string {
  return value === null || value === undefined ? "Not recorded" : formatCount(value);
}

function SummaryBody({
  summary,
  entryLabel,
  onRefresh,
  refreshing,
}: {
  summary: InboundReviewSummary;
  entryLabel: string;
  onRefresh: () => void;
  refreshing: boolean;
}) {
  const reasons = summary.reasonCounts ?? [];
  const entries = summary.reviews ?? [];
  const ingest = summary.ingestState;
  const scan = summary.latestScan;
  const reasonTitle =
    summary.openReviewCount === 0
      ? "No open reviews for this path"
      : `${formatCount(summary.openReviewCount)} open review case(s)`;

  return (
    <div className="stack">
      <Panel
        title="Open review reasons"
        icon={<IconShieldCheck size={17} />}
        actions={
          <Button
            icon={<IconRefresh size={15} />}
            onClick={onRefresh}
            pending={refreshing}
          >
            Refresh
          </Button>
        }
      >
        <Notice
          tone={summary.openReviewCount > 0 ? "warning" : "success"}
          title={`${reasonTitle} · ${entryLabel}`}
        >
          {reasons.length === 0 ? (
            <p className="muted-block">
              No open review case applies to this directory or its descendants.
            </p>
          ) : (
            <div className="table-scroll">
              <table>
                <caption>Open review cases by reason for this path</caption>
                <thead>
                  <tr>
                    <th scope="col">Reason</th>
                    <th scope="col" className="numeric">
                      Count
                    </th>
                    <th scope="col">Missing fields</th>
                  </tr>
                </thead>
                <tbody>
                  {reasons.map((reason) => (
                    <tr key={reason.reasonCode}>
                      <th scope="row">
                        <strong>{reviewReasonLabel(reason.reasonCode)}</strong>
                        <span className="mono-block">{reason.reasonCode}</span>
                        <span className="muted-block">
                          {reviewReasonDescription(reason.reasonCode)}
                        </span>
                      </th>
                      <td className="numeric">{formatCount(reason.count)}</td>
                      <td>
                        {reason.missingFields.length > 0
                          ? reason.missingFields.join(", ")
                          : "None"}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
          <p className="muted-block" style={{ marginTop: 10 }}>
            Direct cases on this path: {formatCount(summary.directOpenReviewCount)}.
            Counts include descendant paths under the selected directory.
          </p>
        </Notice>
      </Panel>

      <Panel title="Matching open reviews" flush>
        {entries.length === 0 ? (
          <div className="empty">
            No open review rows apply to this path or its descendants.
          </div>
        ) : (
          <DataTable
            rows={entries}
            columns={REVIEW_COLUMNS}
            rowKey={(review) => review.id}
            caption={`Open review cases under ${entryLabel}`}
            minWidth={760}
          />
        )}
        {summary.reviewsTruncated ? (
          <p className="muted-block" style={{ padding: "10px 14px" }}>
            Showing a bounded subset of matching reviews.{" "}
            <NavLink to="/corrections/reviews">Open the review queue</NavLink> for the
            complete list.
          </p>
        ) : null}
      </Panel>

      <Panel title="Watcher and ingest diagnostics">
        <div className="split">
          <div>
            <h3>Latest ingest state</h3>
            {ingest ? (
              <KeyValueList
                items={[
                  {
                    term: "Last job state",
                    value: ingest.lastJobState ? (
                      <StatusPill
                        {...jobStatus(ingest.lastJobState)}
                        tooltip={`Server job state: ${ingest.lastJobState}`}
                      />
                    ) : (
                      "No job recorded"
                    ),
                  },
                  {
                    term: "Reason code",
                    value: ingest.reasonCode ? (
                      <span>
                        <span className="mono">{ingest.reasonCode}</span>
                        <span className="muted-block">
                          {reviewReasonDescription(ingest.reasonCode)}
                        </span>
                      </span>
                    ) : (
                      "None"
                    ),
                  },
                  {
                    term: "Failure class",
                    value: ingest.failureClass ?? "None",
                  },
                  {
                    term: "Unchanged since last attempt",
                    value: ingest.unchangedSinceLastAttempt ? "Yes" : "No",
                  },
                  {
                    term: "Last scanned",
                    value: formatDateTime(ingest.lastScannedAtMs),
                  },
                  {
                    term: "Last job updated",
                    value: ingest.lastJobUpdatedAtMs
                      ? formatDateTime(ingest.lastJobUpdatedAtMs)
                      : "Not recorded",
                  },
                  {
                    term: "Last job id",
                    value: ingest.lastJobId ? (
                      <span className="mono-block">{ingest.lastJobId}</span>
                    ) : (
                      "None"
                    ),
                  },
                ]}
              />
            ) : (
              <p className="muted-block">
                No watcher state is recorded for this exact path. New or unvisited
                directories may not have a scan-state row yet.
              </p>
            )}
          </div>
          <div>
            <h3>Latest watcher scan</h3>
            {scan ? (
              <KeyValueList
                items={[
                  {
                    term: "Drop directory",
                    value: <span className="mono-block">{scan.dropDirectory}</span>,
                  },
                  {
                    term: "Scan job state",
                    value: scan.state ? (
                      <StatusPill
                        {...jobStatus(scan.state)}
                        tooltip={`Server job state: ${scan.state}`}
                      />
                    ) : (
                      "No scan job recorded"
                    ),
                  },
                  {
                    term: "Failure / reason",
                    value: scan.reasonCode ? (
                      <span>
                        <span className="mono">{scan.reasonCode}</span>
                        {scan.failureClass ? ` (${scan.failureClass})` : ""}
                      </span>
                    ) : (
                      "None"
                    ),
                  },
                  {
                    term: "Scanned",
                    value: scan.scannedAtMs
                      ? formatDateTime(scan.scannedAtMs)
                      : "Not recorded",
                  },
                  {
                    term: "Candidates",
                    value: scanCount(scan.candidates),
                  },
                  {
                    term: "Enqueued",
                    value: scanCount(scan.enqueued),
                  },
                  {
                    term: "Deferred",
                    value: scanCount(scan.deferred),
                  },
                  {
                    term: "Skipped",
                    value: scanCount(scan.skipped),
                  },
                  {
                    term: "Removed",
                    value: scanCount(scan.removed),
                  },
                  {
                    term: "Empty directories removed",
                    value: scanCount(scan.emptyDirsRemoved),
                  },
                  {
                    term: "Root audio files ignored",
                    value: scanCount(scan.rootAudioFilesIgnored),
                  },
                ]}
              />
            ) : (
              <p className="muted-block">
                No watcher scan information is available for this volume.
              </p>
            )}
            {scan?.rootAudioFilesIgnored && scan.rootAudioFilesIgnored > 0 ? (
              <Notice tone="warning" title="Loose files in the drop root">
                {formatCount(scan.rootAudioFilesIgnored)} loose audio file(s) in the
                drop root are ignored. Move them into their own release folder to have
                them evaluated.
              </Notice>
            ) : null}
          </div>
        </div>
      </Panel>

      <div className="button-row">
        <LinkButton to="/corrections/reviews" variant="primary">
          Open review queue
        </LinkButton>
        <span className="form-note">
          This dialog is read-only. Resolve or reject cases from the review detail page
          with an explicit note.
        </span>
      </div>
    </div>
  );
}

export function InboundReviewDialog({
  opened,
  volumeId,
  relativePath,
  entryLabel,
  onClose,
}: {
  opened: boolean;
  volumeId: string;
  relativePath: string;
  entryLabel: string;
  onClose: () => void;
}) {
  const summary = useApiResource(
    (signal) => browseInboundReviews(volumeId, relativePath, 200, 100, signal),
    `inbound-reviews-dialog:${volumeId}:${relativePath}`,
    { enabled: opened },
  );
  return (
    <Modal
      opened={opened}
      onClose={onClose}
      title={
        <span className="dialog-title">Inbound diagnostics · {entryLabel || "/"}</span>
      }
      size="xl"
      closeOnClickOutside
      closeOnEscape
      closeButtonProps={{ "aria-label": "Close inbound diagnostics" }}
    >
      {!opened ? null : (
        <>
          <p className="dialog-intro">
            Path: <span className="mono-block">{relativePath || "/"}</span>
          </p>
          <AsyncBoundary
            status={summary.status}
            error={summary.error}
            data={summary.data}
            onRetry={summary.reload}
            loadingLabel="Loading inbound review diagnostics"
            forbiddenCapability="admin_catalog"
            stale={summary.stale}
            updatedAt={summary.updatedAt}
          >
            {summary.data ? (
              <SummaryBody
                summary={summary.data}
                entryLabel={entryLabel || relativePath || "/"}
                onRefresh={summary.reload}
                refreshing={summary.refreshing}
              />
            ) : null}
          </AsyncBoundary>
          {summary.error ? (
            <MutationError error={summary.error} onReRead={summary.reload} />
          ) : null}
        </>
      )}
    </Modal>
  );
}
