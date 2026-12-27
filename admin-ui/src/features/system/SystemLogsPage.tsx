import { useEffect, useState } from "react";
import { IconFileText, IconRefresh, IconSearch, IconX } from "@tabler/icons-react";
import { listAdminLogs } from "../../api/endpoints";
import type { AdminLogEntry, AdminLogsPage } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useListNavigation } from "../../shared/useListNavigation";
import { usePageTitle } from "../../shared/usePageTitle";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import {
  AsyncBoundary,
  EmptyState,
  ForbiddenState,
} from "../../design-system/AsyncBoundary";
import { Button } from "../../design-system/Button";
import { DataTable, type Column } from "../../design-system/DataTable";
import { PageHeader, Panel, StatusPill } from "../../design-system/layout";
import { CursorFooter } from "../../design-system/Pagination";
import { formatDateTime } from "../../shared/format";

const LEVELS = ["", "error", "warn", "info", "debug", "trace"] as const;

type LevelTone = "danger" | "warning" | "info" | "neutral";

function levelTone(level: string): LevelTone {
  switch (level.toUpperCase()) {
    case "ERROR":
      return "danger";
    case "WARN":
      return "warning";
    case "INFO":
      return "info";
    default:
      return "neutral";
  }
}

function formatFields(fields: Record<string, string>): string {
  const entries = Object.entries(fields);
  if (entries.length === 0) return "";
  return entries.map(([k, v]) => `${k}=${v}`).join(" ");
}

export function SystemLogsPage() {
  usePageTitle("View Logs");
  const capabilities = useCapabilities();
  const denied = capabilities.check("admin_jobs") === "denied";
  const navigation = useListNavigation();

  const qParam = navigation.params.get("q") ?? "";
  const levelParam = navigation.params.get("level") ?? "";
  const targetParam = navigation.params.get("target") ?? "";

  const [searchInput, setSearchInput] = useState(qParam);
  const [targetInput, setTargetInput] = useState(targetParam);
  const [autoRefresh, setAutoRefresh] = useState(false);

  const logs = useApiResource<AdminLogsPage>(
    (signal) =>
      listAdminLogs(
        {
          q: qParam || undefined,
          level: levelParam || undefined,
          target: targetParam || undefined,
          cursor: navigation.cursor ?? undefined,
          limit: navigation.limit,
        },
        signal,
      ),
    `admin-logs:${qParam}:${levelParam}:${targetParam}:${navigation.cursor ?? ""}:${navigation.limit}`,
    { enabled: !denied, keepPreviousData: true },
  );
  const reloadLogs = logs.reload;

  useEffect(() => {
    if (!autoRefresh || denied) return;
    const id = window.setInterval(() => {
      reloadLogs();
    }, 5000);
    return () => window.clearInterval(id);
  }, [autoRefresh, denied, reloadLogs]);

  const hasFilters = Boolean(qParam || levelParam || targetParam);

  const columns: Array<Column<AdminLogEntry>> = [
    {
      key: "time",
      header: "Timestamp",
      render: (entry) => (
        <span className="mono small" style={{ whiteSpace: "nowrap" }}>
          {formatDateTime(entry.timestampMillis)}
        </span>
      ),
    },
    {
      key: "level",
      header: "Level",
      render: (entry) => (
        <StatusPill tone={levelTone(entry.level)} label={entry.level} />
      ),
    },
    {
      key: "target",
      header: "Component",
      render: (entry) => (
        <span className="mono small" style={{ wordBreak: "break-word" }}>
          {entry.target}
        </span>
      ),
    },
    {
      key: "message",
      header: "Message & Fields",
      render: (entry) => {
        const extra = formatFields(entry.fields);
        return (
          <div className="stack-xs" style={{ gap: 2 }}>
            <span style={{ wordBreak: "break-word" }}>{entry.message}</span>
            {extra ? (
              <span
                className="mono small muted"
                style={{ wordBreak: "break-word", opacity: 0.85 }}
              >
                {extra}
              </span>
            ) : null}
          </div>
        );
      },
    },
  ];

  const applyFilters = (event: React.FormEvent) => {
    event.preventDefault();
    navigation.setFilters({
      q: searchInput.trim() || null,
      target: targetInput.trim() || null,
    });
  };

  return (
    <>
      <PageHeader
        eyebrow="System"
        title="View Logs"
        description="Unified searchable Melodee server logs from the bounded in-memory tracing ring buffer (newest first, secrets redacted)."
        actions={
          <>
            <label
              className="row-between small"
              style={{ gap: 6, cursor: "pointer", padding: "0 8px" }}
            >
              <input
                type="checkbox"
                checked={autoRefresh}
                onChange={(event) => setAutoRefresh(event.target.checked)}
              />
              <span>Auto-refresh (5s)</span>
            </label>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={logs.reload}
              disabled={denied}
            >
              Refresh
            </Button>
          </>
        }
      />

      {denied ? (
        <ForbiddenState capability="admin_jobs" retry={logs.reload} />
      ) : (
        <div className="stack">
          <Panel title="Filters" icon={<IconSearch size={17} />}>
            <form
              onSubmit={applyFilters}
              className="row-between"
              style={{ gap: 10, flexWrap: "wrap", alignItems: "flex-end" }}
            >
              <label className="field" style={{ flex: "2 1 240px" }}>
                <span>Search</span>
                <input
                  type="search"
                  placeholder="Search message, target, or structured fields…"
                  value={searchInput}
                  onChange={(event) => setSearchInput(event.target.value)}
                />
              </label>

              <label className="field" style={{ flex: "0 1 150px" }}>
                <span>Level</span>
                <select
                  aria-label="Log level"
                  value={levelParam}
                  onChange={(event) =>
                    navigation.setFilter("level", event.target.value || null)
                  }
                >
                  {LEVELS.map((lvl) => (
                    <option key={lvl || "all"} value={lvl}>
                      {lvl ? lvl.toUpperCase() : "All levels"}
                    </option>
                  ))}
                </select>
              </label>

              <label className="field" style={{ flex: "1 1 200px" }}>
                <span>Component / Target</span>
                <input
                  type="text"
                  placeholder="e.g. artwork_manager, jobs_runtime"
                  value={targetInput}
                  onChange={(event) => setTargetInput(event.target.value)}
                />
              </label>

              <div className="row-between" style={{ gap: 8 }}>
                <Button variant="primary" type="submit" icon={<IconSearch size={15} />}>
                  Filter
                </Button>
                {hasFilters ? (
                  <Button
                    type="button"
                    icon={<IconX size={15} />}
                    onClick={() => {
                      setSearchInput("");
                      setTargetInput("");
                      navigation.setFilters({ q: null, level: null, target: null });
                    }}
                  >
                    Clear
                  </Button>
                ) : null}
              </div>
            </form>
          </Panel>

          <Panel
            title="Unified Logs"
            icon={<IconFileText size={17} />}
            sub={
              logs.data
                ? `${logs.data.totalMatched.toLocaleString()} matched · ${logs.data.bufferCount.toLocaleString()} / ${logs.data.bufferCapacity.toLocaleString()} retained · filter: ${logs.data.logFilter}`
                : undefined
            }
          >
            <AsyncBoundary
              status={logs.status}
              error={logs.error}
              data={logs.data}
              onRetry={logs.reload}
              stale={logs.stale}
              updatedAt={logs.updatedAt}
              forbiddenCapability="admin_jobs"
            >
              {logs.data ? (
                <>
                  <DataTable
                    rows={logs.data.items}
                    columns={columns}
                    rowKey={(entry) => String(entry.seq)}
                    caption="Unified Melodee server logs"
                    minWidth={760}
                    empty={
                      <EmptyState title="No matching log entries">
                        {hasFilters
                          ? "No retained log entries match your current filters."
                          : "No log entries have been captured in this process yet."}
                      </EmptyState>
                    }
                  />
                  <div className="table-footer">
                    <CursorFooter
                      pageSize={navigation.limit}
                      onPageSize={navigation.setLimit}
                      hasPrevious={navigation.hasPrevious}
                      hasNext={Boolean(logs.data.nextCursor)}
                      onPrevious={navigation.previous}
                      onNext={() => {
                        if (logs.data?.nextCursor) {
                          navigation.next(logs.data.nextCursor);
                        }
                      }}
                      busy={logs.status === "loading"}
                      shown={logs.data.items.length}
                      totalKnown={logs.data.totalMatched}
                      coverage={`buffer ${logs.data.bufferCount}/${logs.data.bufferCapacity}`}
                    />
                  </div>
                </>
              ) : null}
            </AsyncBoundary>
          </Panel>
        </div>
      )}
    </>
  );
}
