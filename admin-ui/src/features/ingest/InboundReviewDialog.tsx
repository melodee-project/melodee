import { useState } from "react";
import { Modal } from "@mantine/core";
import { IconRefresh, IconShieldCheck } from "@tabler/icons-react";
import { NavLink } from "react-router";
import { browseInboundReviews, inboundAction } from "../../api/endpoints";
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
  onAction,
  actionPending,
  actionMessage,
  actionError,
  ignoreReason,
  onIgnoreReasonChange,
  metadataDraft,
  onMetadataDraftChange,
}: {
  summary: InboundReviewSummary;
  entryLabel: string;
  onRefresh: () => void;
  refreshing: boolean;
  onAction: (action: "retry" | "ignore" | "unignore" | "metadata") => void;
  actionPending: string | null;
  actionMessage: string | null;
  actionError: string | null;
  ignoreReason: string;
  onIgnoreReasonChange: (value: string) => void;
  metadataDraft: string;
  onMetadataDraftChange: (value: string) => void;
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
                  {
                    term: "Watcher skip status",
                    value: ingest.ignored
                      ? "Ignored / quarantined by operator"
                      : ingest.stableHandled
                        ? "Stable-handled terminal failure (skipped until retry or content change)"
                        : "Emitted when quiescent",
                  },
                  {
                    term: "Source policy revision",
                    value: String(ingest.sourceRevision),
                  },
                  ...(ingest.ignored
                    ? [
                        {
                          term: "Ignored by",
                          value: ingest.ignoredBy ?? "Unknown",
                        },
                        {
                          term: "Ignore reason",
                          value: ingest.ignoreReason ?? "None",
                        },
                        {
                          term: "Ignored at",
                          value: ingest.ignoredAtMs
                            ? formatDateTime(ingest.ignoredAtMs)
                            : "Not recorded",
                        },
                      ]
                    : []),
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
                  {
                    term: "Stable-handled skipped",
                    value: scanCount(scan.stableHandledSkipped),
                  },
                  {
                    term: "Ignored paths skipped",
                    value: scanCount(scan.ignoredSkipped),
                  },
                  {
                    term: "Ignored root files (any kind)",
                    value: scanCount(scan.ignoredRootFiles),
                  },
                  {
                    term: "Residue directories",
                    value: scanCount(scan.residueDirs),
                  },
                  {
                    term: "Excluded audiobook sources",
                    value: scanCount(scan.excludedSkipped),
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
            {(scan?.ignoredRootFiles ?? 0) > (scan?.rootAudioFilesIgnored ?? 0) ? (
              <Notice tone="info" title="Other loose root files ignored">
                Drop-root files are reported per type (audio, .m4b audiobook, downloader
                state, artwork/metadata and other non-media). They are never treated as
                a release by the watcher.
              </Notice>
            ) : null}
            {(scan?.excludedSkipped ?? 0) > 0 ? (
              <Notice tone="info" title="Excluded audiobook/spoken-word sources">
                {formatCount(scan?.excludedSkipped ?? 0)} directory(ies) were classified
                as excluded audiobook or spoken-word content (stable reason
                <span className="mono"> content.excluded</span>) and were not enqueued
                as music releases.
              </Notice>
            ) : null}
            {(scan?.stableHandledSkipped ?? 0) > 0 ? (
              <Notice tone="warning" title="Stable-handled paths skipped">
                {formatCount(scan?.stableHandledSkipped ?? 0)} unchanged
                terminal-failure directory(ies) were skipped at emission. Use Retry now
                after fixing media, or supply a metadata override to re-evaluate them.
              </Notice>
            ) : null}
            {(scan?.ignoredSkipped ?? 0) > 0 ? (
              <Notice tone="warning" title="Operator-ignored paths skipped">
                {formatCount(scan?.ignoredSkipped ?? 0)} directory(ies) marked
                ignored/quarantined were skipped without deleting media.
              </Notice>
            ) : null}
            {(scan?.residueDirs ?? 0) > 0 ? (
              <Notice tone="info" title="Residue directories observed">
                {formatCount(scan?.residueDirs ?? 0)} media-free residual directory(ies)
                (artwork/sidecar only) were observed. They remain under the existing
                janitor/report policy and can be ignored or removed explicitly.
              </Notice>
            ) : null}
          </div>
        </div>
      </Panel>

      <Panel title="Operator actions" icon={<IconRefresh size={17} />}>
        <div className="stack">
          {ingest?.ignored ? (
            <Notice tone="warning" title="This path is ignored">
              The watcher skips this path without deleting media. Retry re-evaluates it
              immediately; Unignore clears scan state so the watcher re-discovers it.
            </Notice>
          ) : (
            <Notice tone="info" title="Retry or quarantine this path">
              Retry enqueues an ordinary ingest job and refreshes watcher state. Ignore
              marks the path skipped without deleting or moving media.
            </Notice>
          )}
          <label htmlFor="inbound-ignore-reason" className="field">
            <span>Ignore reason (optional)</span>
            <input
              id="inbound-ignore-reason"
              value={ignoreReason}
              onChange={(event) => onIgnoreReasonChange(event.target.value)}
              disabled={Boolean(actionPending)}
              maxLength={1000}
              placeholder="e.g. missing tags; waiting for a re-rip"
              style={{
                minHeight: 36,
                border: "1px solid var(--border-control)",
                borderRadius: 6,
                padding: "6px 8px",
                background: "var(--surface)",
                color: "var(--text)",
              }}
            />
          </label>
          <label htmlFor="inbound-metadata-override" className="field">
            <span>Metadata override JSON (optional)</span>
            <textarea
              id="inbound-metadata-override"
              value={metadataDraft}
              onChange={(event) => onMetadataDraftChange(event.target.value)}
              disabled={Boolean(actionPending)}
              rows={5}
              placeholder='{"title":"Release title","artist":"Main artist","year":2026,"tracks":[{"file":"01.flac","number":1,"title":"Track title"}]}'
              style={{
                width: "100%",
                border: "1px solid var(--border-control)",
                borderRadius: 6,
                padding: "6px 8px",
                background: "var(--surface)",
                color: "var(--text)",
                fontFamily: "var(--mono, monospace)",
                fontSize: 12,
              }}
            />
          </label>
          <div className="button-row">
            <Button
              onClick={() => onAction("retry")}
              pending={actionPending === "retry"}
              disabled={Boolean(actionPending)}
            >
              Retry now
            </Button>
            <Button
              onClick={() => onAction("metadata")}
              pending={actionPending === "metadata"}
              disabled={Boolean(actionPending) || metadataDraft.trim().length === 0}
            >
              Save metadata &amp; retry
            </Button>
            {ingest?.ignored ? (
              <Button
                onClick={() => onAction("unignore")}
                pending={actionPending === "unignore"}
                disabled={Boolean(actionPending)}
              >
                Unignore / re-discover
              </Button>
            ) : (
              <Button
                onClick={() => onAction("ignore")}
                pending={actionPending === "ignore"}
                disabled={Boolean(actionPending)}
              >
                Ignore / quarantine
              </Button>
            )}
          </div>
          {actionMessage ? (
            <Notice tone="success" title="Action completed">
              {actionMessage}
            </Notice>
          ) : null}
          {actionError ? (
            <Notice tone="danger" title="Action failed">
              {actionError}
            </Notice>
          ) : null}
        </div>
      </Panel>

      <div className="button-row">
        <LinkButton to="/corrections/reviews" variant="primary">
          Open review queue
        </LinkButton>
        <span className="form-note">
          Resolve or reject review cases from the review detail page with an explicit
          note. Retry/Ignore above manage the source path in the drop.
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
  const [actionPending, setActionPending] = useState<string | null>(null);
  const [actionMessage, setActionMessage] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [ignoreReason, setIgnoreReason] = useState("");
  const [metadataDraft, setMetadataDraft] = useState("");
  const runAction = async (action: "retry" | "ignore" | "unignore" | "metadata") => {
    setActionPending(action);
    setActionMessage(null);
    setActionError(null);
    try {
      let metadata: Record<string, unknown> | undefined;
      if (action === "metadata") {
        let parsed: unknown;
        try {
          parsed = JSON.parse(metadataDraft);
        } catch {
          setActionError("Metadata override must be valid JSON.");
          setActionPending(null);
          return;
        }
        if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
          setActionError("Metadata override must be a JSON object.");
          setActionPending(null);
          return;
        }
        metadata = parsed as Record<string, unknown>;
      }
      const outcome = await inboundAction(
        volumeId,
        relativePath,
        action,
        action === "ignore" ? ignoreReason : undefined,
        metadata,
      );
      setActionMessage(
        action === "metadata" && outcome.jobId
          ? `Metadata override saved; retry enqueued ingest job ${outcome.jobId}.`
          : action === "retry" && outcome.jobId
            ? `Retry enqueued ingest job ${outcome.jobId}.`
            : action === "ignore"
              ? "Path ignored; the watcher will skip it without deleting media."
              : "Path re-armed; the next scan will re-discover it.",
      );
      summary.reload();
    } catch (error) {
      setActionError(error instanceof Error ? error.message : "The action failed.");
    } finally {
      setActionPending(null);
    }
  };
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
                onAction={runAction}
                actionPending={actionPending}
                actionMessage={actionMessage}
                actionError={actionError}
                ignoreReason={ignoreReason}
                onIgnoreReasonChange={setIgnoreReason}
                metadataDraft={metadataDraft}
                onMetadataDraftChange={setMetadataDraft}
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
