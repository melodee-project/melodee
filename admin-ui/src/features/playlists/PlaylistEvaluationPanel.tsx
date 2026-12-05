import { useEffect, useState } from "react";
import { IconInfoCircle, IconPlayerPlay, IconRefresh } from "@tabler/icons-react";
import { trackStreamUrl } from "../../api/endpoints";
import type { PlaylistEvaluationItem } from "../../api/types";
import { formatDateTime } from "../../shared/format";
import { Button } from "../../design-system/Button";
import { EmptyState, ErrorState, StaleNotice } from "../../design-system/AsyncBoundary";
import { Notice, Panel, KeyValueList, StatusPill } from "../../design-system/layout";
import { DataTable, type Column } from "../../design-system/DataTable";
import { CursorFooter } from "../../design-system/Pagination";
import { TrackPreview } from "../../design-system/TrackPreview";
import {
  durationCoverageLabel,
  formatDurationMillis,
  policyLabel,
} from "./dynamicPlaylist";
import type {
  EvaluationMode,
  PlaylistEvaluationController,
} from "./usePlaylistEvaluation";

const MODE_EXPLANATION: Record<EvaluationMode, string> = {
  explicit:
    "Explicit selection returns exactly the definition's predicate order and cap. No playback exclusions are applied.",
  automatic:
    "Automatic selection additionally applies your saved playback exclusions before the cap. Random order alone does not apply genre or dislike exclusions.",
};

function DurationValue({ item }: { item: PlaylistEvaluationItem }) {
  return (
    <span className="num">
      {item.durationMillis === null || item.durationMillis === undefined
        ? "Unknown duration"
        : formatDurationMillis(item.durationMillis)}
    </span>
  );
}

/**
 * Ordered result review for one bounded evaluation. Paging always reuses the
 * evaluation id; the panel never starts a new shuffle implicitly.
 */
export function PlaylistEvaluationPanel({
  controller,
  scope,
  communityScope,
  previewLabel = "Preview results",
  onPreview,
  startDisabled = false,
  startDisabledReason,
  canStart = true,
  title = "Results preview",
  showModeSelector = true,
  legacyPolicy = false,
  evaluatedFor = "your account",
}: {
  controller: PlaylistEvaluationController;
  scope: "catalog" | "personal";
  communityScope: boolean;
  previewLabel?: string;
  onPreview: () => void;
  startDisabled?: boolean;
  startDisabledReason?: string;
  canStart?: boolean;
  title?: string;
  showModeSelector?: boolean;
  legacyPolicy?: boolean;
  evaluatedFor?: string;
}) {
  const { page, status, error, invalidation, mode, setMode } = controller;
  const [selectedTrack, setSelectedTrack] = useState<PlaylistEvaluationItem | null>(
    null,
  );
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 30_000);
    return () => window.clearInterval(timer);
  }, []);
  const busy = status === "starting" || status === "paging";
  const isEmpty = page !== null && page.items.length === 0;
  const randomOrder = page?.appliedPolicy.order === "random";
  const expired = page !== null && now > 0 && page.expiresAtMillis <= now;
  const modeExplanation = MODE_EXPLANATION[mode];

  const columns: ReadonlyArray<Column<PlaylistEvaluationItem>> = [
    {
      key: "ordinal",
      header: "#",
      numeric: true,
      width: "64px",
      render: (item) => <span className="num">{item.ordinal}</span>,
    },
    {
      key: "title",
      header: "Track",
      render: (item) => (
        <div>
          <span className="row-strong">{item.title}</span>
          <span className="row-sub mono">{item.trackId}</span>
        </div>
      ),
    },
    {
      key: "duration",
      header: "Duration",
      render: (item) => <DurationValue item={item} />,
    },
    {
      key: "availability",
      header: "Availability",
      render: (item) =>
        item.available ? (
          <StatusPill tone="success" label="Available" />
        ) : (
          <StatusPill
            tone="warning"
            label="Unavailable"
            tooltip="No playable preferred asset is currently reported for this Track."
          />
        ),
    },
    {
      key: "preview",
      header: <span className="visually-hidden">Preview</span>,
      srOnlyHeader: true,
      render: (item) => (
        <Button
          compact
          icon={<IconPlayerPlay size={13} />}
          aria-label={`Select ${item.title} for Track preview`}
          onClick={() =>
            setSelectedTrack((current) =>
              current?.occurrenceId === item.occurrenceId ? null : item,
            )
          }
        >
          Preview
        </Button>
      ),
    },
  ];

  return (
    <Panel
      title={title}
      id="playlist-evaluation-panel"
      actions={
        <div className="button-row">
          <Button
            variant="primary"
            icon={<IconPlayerPlay size={14} />}
            pending={status === "starting"}
            onClick={onPreview}
            disabled={!canStart || startDisabled || busy || legacyPolicy}
            title={startDisabledReason}
          >
            {previewLabel}
          </Button>
          {page ? (
            <Button
              icon={<IconRefresh size={14} />}
              onClick={() => void controller.refresh()}
              disabled={busy}
            >
              {randomOrder ? "New shuffle" : "Refresh results"}
            </Button>
          ) : null}
        </div>
      }
    >
      <div className="stack-sm">
        {legacyPolicy ? (
          <Notice tone="warning" title="Legacy result policy">
            <p>
              This definition has no explicit bounded policy. A preview would be an
              unbounded legacy evaluation, so this panel does not render one. Edit the
              definition and save an explicit order and maximum to enable evaluation.
            </p>
          </Notice>
        ) : null}

        {showModeSelector ? (
          <fieldset className="field playlist-mode">
            <legend>Selection mode</legend>
            <label>
              <input
                type="radio"
                name="evaluation-mode"
                value="explicit"
                checked={mode === "explicit"}
                onChange={() => setMode("explicit")}
              />
              Explicit selection
            </label>
            <label>
              <input
                type="radio"
                name="evaluation-mode"
                value="automatic"
                checked={mode === "automatic"}
                onChange={() => setMode("automatic")}
              />
              Apply my automatic playback exclusions
            </label>
            <small>{modeExplanation}</small>
          </fieldset>
        ) : null}

        <p className="muted-block">
          Evaluated for {evaluatedFor}.{" "}
          {communityScope
            ? "Only opted-in, active accounts contribute to community fields; no listener identity, rating value or count is exposed."
            : "Personal preference and history fields use the current listener only."}
        </p>
        {scope === "catalog" ? (
          <p className="muted-block">
            This catalog template is evaluated with your own listener context. Another
            administrator evaluating the same definition may get different resulting
            Tracks.
          </p>
        ) : null}
        {startDisabledReason ? (
          <p className="muted-block">{startDisabledReason}</p>
        ) : null}

        {invalidation ? (
          <Notice tone="warning" title={invalidation.title}>
            <p>{invalidation.detail}</p>
            <div className="button-row">
              <Button
                icon={<IconRefresh size={14} />}
                onClick={() => void controller.refresh()}
                disabled={busy}
              >
                {randomOrder ? "Start a new shuffle" : "Refresh results"}
              </Button>
            </div>
          </Notice>
        ) : null}

        {status === "error" && error ? (
          page ? (
            <StaleNotice
              message="The last evaluation page could not be refreshed. The previously loaded page is retained and labeled stale."
              onRetry={() => controller.reload()}
            />
          ) : (
            <ErrorState error={error} onRetry={() => controller.reload()} />
          )
        ) : null}

        {status === "starting" ? (
          <div role="status" aria-live="polite" className="muted-block">
            Starting the evaluation…
          </div>
        ) : null}

        {page ? (
          <>
            <div className="chips" aria-label="Evaluation summary">
              <span className="chip">
                Mode: {page.mode === "automatic" ? "Automatic" : "Explicit"}
              </span>
              <span className="chip">Policy: {policyLabel(page.appliedPolicy)}</span>
              <span className="chip">
                {randomOrder ? "Stable shuffle · refresh to reshuffle" : "Stable order"}
              </span>
              {expired ? (
                <span className="chip">Expired · refresh required</span>
              ) : null}
            </div>
            <KeyValueList
              items={[
                {
                  term: "Result count",
                  value: `${page.resultCount} of ${page.appliedPolicy.maxTracks} cap`,
                },
                {
                  term: "More matches",
                  value: page.hasMoreMatches
                    ? "Yes — more matches exist beyond the configured cap"
                    : "No additional matching Track beyond this result",
                },
                { term: "Evaluated", value: formatDateTime(page.evaluatedAtMillis) },
                {
                  term: "Expires",
                  value: formatDateTime(page.expiresAtMillis),
                },
                {
                  term: "Duration coverage",
                  value: durationCoverageLabel(
                    page.resultCount,
                    page.knownDurationMillis,
                    page.unknownDurationCount,
                  ),
                },
                { term: "Applied mode", value: page.mode },
                {
                  term: "Evaluation id",
                  value: <span className="mono-block">{page.evaluationId}</span>,
                },
              ]}
            />

            {isEmpty ? (
              legacyPolicy ? (
                <Notice tone="warning" title="No explicit policy">
                  <p>
                    A legacy definition cannot produce a bounded preview. Save an
                    explicit policy first.
                  </p>
                </Notice>
              ) : (
                <EmptyState title="No Tracks matched">
                  {communityScope ? (
                    <p>
                      No Track currently matches the community predicate. Only accounts
                      that explicitly opted in to rating sharing and are still active
                      contribute to this population; this is not a claim that nobody has
                      rated anything.
                    </p>
                  ) : (
                    <p>
                      No Track matched this predicate for the current listener. The
                      query uses your own preference and history facts; it does not read
                      another account&apos;s state.
                    </p>
                  )}
                  <p>
                    An empty evaluated result is not a save error and no Track was
                    changed.
                  </p>
                </EmptyState>
              )
            ) : (
              <>
                <p className="muted-block">
                  The contract's evaluation page returns Track identity, captured title,
                  duration and current availability. Artist/Release context is not part
                  of this batch; no per-row request is made to invent it.
                </p>
                <DataTable
                  rows={page.items}
                  columns={columns}
                  rowKey={(item) => item.occurrenceId}
                  caption={`Ordered evaluated Tracks, page starting at ordinal ${
                    page.items[0]?.ordinal ?? 0
                  }`}
                  minWidth={640}
                />
                <CursorFooter
                  pageSize={controller.pageSize}
                  onPageSize={controller.changePageSize}
                  hasPrevious={controller.canPrevious}
                  hasNext={controller.canNext}
                  onPrevious={controller.previous}
                  onNext={controller.next}
                  busy={busy}
                  shown={page.items.length}
                  totalKnown={page.resultCount}
                  coverage="Ordered by the applied policy; pages reuse the same evaluation"
                />
              </>
            )}

            {selectedTrack ? (
              <div className="playlist-track-preview">
                <div className="section-head">
                  <h3>Selected Track preview</h3>
                  <Button compact onClick={() => setSelectedTrack(null)}>
                    Close preview
                  </Button>
                </div>
                <TrackPreview
                  streamUrl={trackStreamUrl(selectedTrack.trackId)}
                  title={selectedTrack.title}
                  playable={selectedTrack.available}
                  compact
                />
              </div>
            ) : null}
          </>
        ) : status !== "starting" && status !== "error" && status !== "invalidated" ? (
          <p className="muted-block">
            <IconInfoCircle size={14} aria-hidden="true" /> No evaluation has been
            started. Definition metadata is shown without executing the query.
          </p>
        ) : null}
      </div>
    </Panel>
  );
}
