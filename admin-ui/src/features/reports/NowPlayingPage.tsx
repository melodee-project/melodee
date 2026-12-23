import { useEffect } from "react";
import {
  IconActivity,
  IconDevices,
  IconMusic,
  IconRefresh,
  IconUsers,
} from "@tabler/icons-react";
import { getAdminNowPlaying } from "../../api/endpoints";
import type { NowPlayingItem } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import {
  formatCount,
  formatDateTime,
  formatDuration,
  humanizeToken,
  shortId,
} from "../../shared/format";
import { PageHeader, Panel, StatusPill } from "../../design-system/layout";
import { MetricGrid } from "../../design-system/MetricGrid";
import { DataTable, type Column } from "../../design-system/DataTable";
import { AsyncBoundary, EmptyState } from "../../design-system/AsyncBoundary";
import { Button } from "../../design-system/Button";

const REFRESH_MS = 15_000;

const COLUMNS: ReadonlyArray<Column<NowPlayingItem>> = [
  {
    key: "track",
    header: "Track",
    render: (item) => (
      <span className="id-cell">
        {item.trackTitle}
        <span className="row-sub">
          {item.durationMillis > 0
            ? formatDuration(item.durationMillis)
            : "Duration unavailable"}
        </span>
      </span>
    ),
  },
  {
    key: "artist",
    header: "Artist",
    render: (item) => item.artistName ?? "—",
  },
  {
    key: "release",
    header: "Release",
    render: (item) => item.releaseTitle ?? "—",
  },
  {
    key: "account",
    header: "Account",
    render: (item) => (
      <span className="id-cell">
        {item.accountDisplayName}
        <span className="row-sub">{shortId(item.accountId)}</span>
      </span>
    ),
  },
  {
    key: "device",
    header: "Device",
    render: (item) => (
      <span className="id-cell">
        {item.deviceLabel ?? "Unlabelled device"}
        <span className="row-sub">
          {item.clientName ? `${item.clientName} · ` : ""}
          {humanizeToken(item.protocol)}
        </span>
      </span>
    ),
  },
  {
    key: "started",
    header: "Started",
    render: (item) => formatDateTime(item.startedAtMillis),
  },
  {
    key: "position",
    header: "Position",
    render: (item) =>
      `${formatDuration(item.positionMillis)} / ${
        item.durationMillis > 0 ? formatDuration(item.durationMillis) : "unknown"
      }`,
  },
  {
    key: "threshold",
    header: "Scrobble threshold",
    render: (item) => {
      if (item.scrobbleThresholdReached === undefined) {
        return (
          <span className="id-cell">
            <span className="row-sub">
              {item.playedMs === undefined ? "Not reported" : "Threshold unavailable"}
            </span>
            {item.playedMs === undefined ? null : (
              <span className="row-sub">{formatDuration(item.playedMs)} played</span>
            )}
          </span>
        );
      }
      return (
        <span className="id-cell">
          <StatusPill
            tone={item.scrobbleThresholdReached ? "success" : "warning"}
            label={
              item.scrobbleThresholdReached
                ? "Scrobble threshold reached"
                : "Below scrobble threshold"
            }
            tooltip="Calculated from the server's current playback policy and this Track's verified duration."
          />
          {item.playedMs === undefined ? null : (
            <span className="row-sub">{formatDuration(item.playedMs)} played</span>
          )}
        </span>
      );
    },
  },
  {
    key: "ends",
    header: "Likely until",
    render: (item) => formatDateTime(item.expectedEndAtMillis),
  },
  {
    key: "state",
    header: "State",
    render: (item) => (
      <StatusPill
        tone={item.state === "playing" ? "success" : "warning"}
        label={humanizeToken(item.state)}
        tooltip="Paused sessions are not returned by the server; a stale presence expires after its grace window."
      />
    ),
  },
];

export function NowPlayingPage() {
  usePageTitle("Now Playing");
  const nowPlaying = useApiResource(
    (signal) => getAdminNowPlaying(signal),
    "admin-now-playing",
  );
  const data = nowPlaying.data;
  const reload = nowPlaying.reload;

  // A Now Playing view is only useful while it is current. Refresh only while
  // the tab is visible so a hidden admin page does not poll indefinitely.
  useEffect(() => {
    const timer = window.setInterval(() => {
      if (document.visibilityState === "visible") reload();
    }, REFRESH_MS);
    return () => window.clearInterval(timer);
  }, [reload]);

  const items = data?.items ?? [];
  const accounts = new Set(items.map((item) => item.accountId));
  const devices = new Set(items.map((item) => item.deviceId));
  const tracks = new Set(items.map((item) => item.trackId));

  return (
    <>
      <PageHeader
        title="Now Playing"
        description="Tracks likely playing across every account and device from explicit client presence, scrobble starts and authenticated stream activity. A threshold badge is shown when listened time and verified duration are known. This view never creates a play and is not a history list."
        actions={
          <Button
            icon={<IconRefresh size={15} />}
            onClick={reload}
            pending={nowPlaying.refreshing}
          >
            Refresh
          </Button>
        }
      />
      <AsyncBoundary
        status={nowPlaying.status}
        error={nowPlaying.error}
        data={data}
        onRetry={reload}
        forbiddenCapability="admin_reports"
        stale={nowPlaying.stale}
        updatedAt={nowPlaying.updatedAt}
        loadingLabel="Loading Now Playing"
      >
        {data ? (
          <div className="stack">
            <MetricGrid
              metrics={[
                {
                  label: "Active sessions",
                  value: formatCount(items.length),
                  note: "One row per account/device",
                  icon: <IconActivity size={18} />,
                  tone: "info",
                },
                {
                  label: "Accounts",
                  value: formatCount(accounts.size),
                  note: "Distinct accounts represented",
                  icon: <IconUsers size={18} />,
                },
                {
                  label: "Devices",
                  value: formatCount(devices.size),
                  note: "Distinct device identities",
                  icon: <IconDevices size={18} />,
                },
                {
                  label: "Tracks",
                  value: formatCount(tracks.size),
                  note: "Distinct Tracks now playing",
                  icon: <IconMusic size={18} />,
                },
              ]}
            />
            <Panel
              title="Likely playing"
              flush
              actions={<span className="hint">Auto-refreshes every 15 seconds</span>}
            >
              {items.length === 0 ? (
                <EmptyState title="Nothing is likely playing right now">
                  A session appears after explicit native presence, a scrobble start
                  notification or an authenticated stream. A completed, skipped or
                  stopped occurrence is cleared and the terminal play remains in the
                  listening history with its completion state. A session also disappears
                  when its remaining Track duration plus the server grace window elapses
                  or when the Track is retired. A Track without a verified duration
                  stays visible for the grace window after its last observation.
                </EmptyState>
              ) : (
                <DataTable
                  rows={items}
                  columns={COLUMNS}
                  rowKey={(item) => `${item.accountId}:${item.deviceId}`}
                  caption="Now Playing sessions"
                  minWidth={1220}
                />
              )}
            </Panel>
            <Panel title="How this list is derived">
              <p className="muted-block">
                A Track is treated as still likely playing while the last reported
                position plus its remaining verified duration, plus a{" "}
                {formatDuration(data.graceMillis)} grace window, has not elapsed. A
                Track with no verified duration falls back to that grace window from its
                last observation. Paused and expired sessions are not returned. The
                server never fabricates a play from this operational state:{" "}
                <code className="code-inline">listening_event</code> remains the
                authoritative listening record. Completion or skip clears the live
                session; the terminal{" "}
                <code className="code-inline">POST /api/v1/plays</code> record remains
                the history fact with its completion state.
              </p>
              <p className="muted-block">
                A native client can send explicit occurrence progress with a playback id
                and cumulative played milliseconds, and may opt stream requests out of
                inference with{" "}
                <code className="code-inline">X-Melodee-Presence: explicit</code>. The
                threshold badge compares that listened time with the server's current
                play policy and the verified Track duration; it is omitted when either
                fact is unavailable.
              </p>
              <p className="muted-block">
                Account and device identity are shown only on this
                <code className="code-inline">admin_reports</code>-gated administrative
                route. OpenSubsonic clients receive only their own account's sessions
                from <code className="code-inline">getNowPlaying</code>.
              </p>
            </Panel>
          </div>
        ) : null}
      </AsyncBoundary>
    </>
  );
}
