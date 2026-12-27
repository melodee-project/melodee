import { useEffect, useMemo, useState } from "react";
import {
  IconActivity,
  IconAlertTriangle,
  IconChevronRight,
  IconDownload,
  IconRefresh,
  IconServer,
  IconShieldCheck,
} from "@tabler/icons-react";
import {
  getHealth,
  getMetrics,
  getReadiness,
  getServedOpenApi,
} from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { useSession } from "../session/SessionProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { downloadText } from "../../shared/download";
import {
  PageHeader,
  Panel,
  Notice,
  SectionHeader,
  StatusPill,
  KeyValueList,
} from "../../design-system/layout";
import { MetricGrid } from "../../design-system/MetricGrid";
import { AsyncBoundary } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";
import {
  formatBinaryBytes,
  formatDateTime,
  formatTime,
  formatUptime,
  humanizeToken,
} from "../../shared/format";

function toHex(buffer: ArrayBuffer): string {
  return [...new Uint8Array(buffer)]
    .map((byte) => byte.toString(16).padStart(2, "0"))
    .join("");
}

export function SystemStatusPage() {
  usePageTitle("System Status");
  const session = useSession();
  const health = useApiResource((signal) => getHealth(signal), "system-health", {
    keepPreviousData: true,
  });
  const readiness = useApiResource(
    (signal) => getReadiness(signal),
    "system-readiness",
    { keepPreviousData: true },
  );
  const metrics = useApiResource((signal) => getMetrics(signal), "system-metrics", {
    keepPreviousData: true,
  });
  const served = useApiResource(
    (signal) => getServedOpenApi(signal),
    "system-served-contract",
    { keepPreviousData: true },
  );
  const [servedHash, setServedHash] = useState<string | null>(null);
  const [hashError, setHashError] = useState<string | null>(null);
  const [contractDetailsOpen, setContractDetailsOpen] = useState<boolean | null>(null);
  const canHash = typeof crypto !== "undefined" && Boolean(crypto.subtle);

  useEffect(() => {
    if (!served.data || !canHash) return;
    let cancelled = false;
    crypto.subtle
      .digest("SHA-256", new TextEncoder().encode(served.data))
      .then((buffer) => {
        if (!cancelled) {
          setServedHash(toHex(buffer));
          setHashError(null);
        }
      })
      .catch(() => {
        if (!cancelled) setHashError("The served contract hash could not be computed.");
      });
    return () => {
      cancelled = true;
    };
  }, [served.data, canHash]);

  const servedInfo = useMemo(() => {
    if (!served.data) return null;
    try {
      const parsed = JSON.parse(served.data) as {
        info?: { version?: unknown; title?: unknown };
        paths?: unknown;
      };
      return {
        version: typeof parsed.info?.version === "string" ? parsed.info.version : null,
        title: typeof parsed.info?.title === "string" ? parsed.info.title : null,
        paths: parsed.paths ? Object.keys(parsed.paths).length : null,
      };
    } catch {
      return null;
    }
  }, [served.data]);

  const hashMatches = servedHash !== null && servedHash === __CONTRACT_SHA256__;
  const versionMatches = servedInfo?.version === __CONTRACT_VERSION__;
  const auth = session.authCapabilities;

  const storageState = readiness.data?.checks?.storage ?? "unknown";
  const databaseState = readiness.data?.checks?.database ?? "unknown";
  const readinessReady = readiness.data?.status === "ready";
  const contractKnown = Boolean(served.data) && servedHash !== null;
  const contractOk = contractKnown && hashMatches && versionMatches;
  const refreshing =
    health.refreshing ||
    readiness.refreshing ||
    metrics.refreshing ||
    served.refreshing;
  const isContractDetailsOpen = contractDetailsOpen ?? (contractKnown && !contractOk);

  return (
    <>
      <PageHeader
        title="System Status"
        description="Service readiness, deployment versions and authentication status."
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={() => {
                health.reload();
                readiness.reload();
                metrics.reload();
                served.reload();
              }}
              pending={refreshing}
            >
              Refresh
            </Button>
            <LinkButton to="/system/doctor">System Doctor</LinkButton>
            <LinkButton to="/system/logs">View Logs</LinkButton>
          </>
        }
      />

      <MetricGrid
        metrics={[
          {
            label: "Readiness",
            value: readiness.data ? humanizeToken(readiness.data.status) : "Unknown",
            note: "Database and storage",
            tone: !readiness.data ? "neutral" : readinessReady ? "success" : "warning",
            icon: <IconShieldCheck size={18} />,
          },
          {
            label: "API liveness",
            value: health.data ? humanizeToken(health.data.status) : "Unknown",
            note: health.data?.service ?? "No health response",
            tone: health.data?.status === "ok" ? "success" : "warning",
            icon: <IconActivity size={18} />,
          },
          {
            label: "Database",
            value: humanizeToken(databaseState),
            note: "Readiness check",
            tone: databaseState === "ok" ? "success" : "warning",
            icon: <IconServer size={18} />,
          },
          {
            label: "Storage",
            value: humanizeToken(storageState),
            note: "Readiness check",
            tone: storageState === "ok" ? "success" : "warning",
            icon: <IconServer size={18} />,
          },
          {
            label: "Uptime",
            value: health.data?.startedAtMillis
              ? (formatUptime(health.data.startedAtMillis) ?? "Unavailable")
              : "Unavailable",
            note: "Since reported process start",
            icon: <IconActivity size={18} />,
          },
          {
            label: "Contract",
            value: contractOk ? "Matched" : contractKnown ? "Mismatch" : "Unknown",
            note: "Admin UI vs served OpenAPI",
            tone: contractOk ? "success" : contractKnown ? "danger" : "neutral",
            icon: <IconShieldCheck size={18} />,
          },
        ]}
      />

      <div className="stack">
        {readiness.data && databaseState !== "ok" ? (
          <Notice
            tone="danger"
            icon={<IconAlertTriangle size={16} />}
            title="Database is not ready"
          >
            The API cannot verify database connectivity. Check PostgreSQL availability
            and open System Doctor for remediation.
          </Notice>
        ) : null}

        {readiness.data && storageState !== "ok" ? (
          <Notice
            tone="warning"
            icon={<IconAlertTriangle size={16} />}
            title="Storage is not ready"
          >
            Diagnostics stay available while storage is missing. Check that the
            configured library path is mounted, readable by the service account, and
            registered with the supported storage setup command. Never create a
            replacement directory in place of a missing NAS mount.
          </Notice>
        ) : null}

        {contractKnown && !contractOk ? (
          <Notice
            tone="danger"
            icon={<IconAlertTriangle size={16} />}
            title="Contract mismatch"
          >
            The Admin UI build and the running API were built from different OpenAPI
            contract revisions. Rebuild and redeploy the Admin UI from the API&apos;s
            contract revision to clear this mismatch.
          </Notice>
        ) : null}

        <div className="grid2">
          <Panel title="Deployment & versions" icon={<IconServer size={17} />}>
            <AsyncBoundary
              status={health.status}
              error={health.error}
              data={health.data}
              onRetry={health.reload}
              stale={health.stale}
              updatedAt={health.updatedAt}
            >
              <KeyValueList
                items={[
                  { term: "Service", value: health.data?.service ?? "—" },
                  {
                    term: "Server version",
                    value:
                      health.data?.version ??
                      session.capabilities?.serverVersion ??
                      "—",
                  },
                  { term: "Admin UI version", value: __APP_VERSION__ },
                  {
                    term: "API contract",
                    value: (
                      <span className="inline-row">
                        <span>{servedInfo?.version ?? __CONTRACT_VERSION__}</span>
                        <StatusPill
                          tone={
                            contractOk
                              ? "success"
                              : contractKnown
                                ? "danger"
                                : "neutral"
                          }
                          label={
                            contractOk
                              ? "Matched"
                              : contractKnown
                                ? "Mismatch"
                                : "Checking…"
                          }
                        />
                      </span>
                    ),
                  },
                  {
                    term: "Source revision",
                    value: <span className="mono-block">{__SOURCE_REVISION__}</span>,
                  },
                  {
                    term: "Last checked",
                    value: health.updatedAt ? formatDateTime(health.updatedAt) : "—",
                  },
                ]}
              />
            </AsyncBoundary>
          </Panel>

          <Panel title="Authentication methods" icon={<IconShieldCheck size={17} />}>
            {auth ? (
              <KeyValueList
                items={[
                  {
                    term: "Magic link",
                    value: (
                      <StatusPill
                        tone={auth.magicLink.enabled ? "success" : "neutral"}
                        label={auth.magicLink.enabled ? "Enabled" : "Disabled"}
                      />
                    ),
                  },
                  {
                    term: "Recovery",
                    value: (
                      <StatusPill
                        tone={auth.recovery.enabled ? "success" : "neutral"}
                        label={auth.recovery.enabled ? "Enabled" : "Disabled"}
                      />
                    ),
                  },
                  {
                    term: "Passkey",
                    value: (
                      <StatusPill
                        tone={auth.passkey.enabled ? "success" : "neutral"}
                        label={auth.passkey.enabled ? "Enabled" : "Disabled"}
                      />
                    ),
                  },
                  {
                    term: "Google",
                    value: (
                      <StatusPill
                        tone={auth.google.enabled ? "success" : "neutral"}
                        label={auth.google.enabled ? "Enabled" : "Disabled"}
                      />
                    ),
                  },
                  {
                    term: "Browser sessions",
                    value: (
                      <StatusPill
                        tone={auth.browserSessions ? "success" : "neutral"}
                        label={auth.browserSessions ? "Enabled" : "Disabled"}
                      />
                    ),
                  },
                  {
                    term: "Bootstrap",
                    value: (
                      <StatusPill
                        tone={auth.bootstrap === "complete" ? "success" : "warning"}
                        label={humanizeToken(auth.bootstrap)}
                      />
                    ),
                  },
                ]}
              />
            ) : (
              <p className="muted-block">
                Authentication capability discovery was unavailable.
              </p>
            )}
          </Panel>
        </div>

        <SectionHeader
          title="Diagnostics"
          hint="Technical details for troubleshooting and deployment verification"
        />

        <div className="stack-sm">
          <details
            className="status-disclosure"
            open={isContractDetailsOpen}
            onToggle={(event) => {
              const next = event.currentTarget.open;
              if (next !== isContractDetailsOpen || contractDetailsOpen !== null) {
                setContractDetailsOpen(next);
              }
            }}
          >
            <summary>
              <span className="status-disclosure-title">
                <IconChevronRight
                  size={15}
                  className="status-disclosure-chevron"
                  aria-hidden="true"
                />
                Contract details
              </span>
              <span className="status-disclosure-meta">
                <StatusPill
                  tone={contractOk ? "success" : contractKnown ? "danger" : "neutral"}
                  label={
                    contractOk ? "Matched" : contractKnown ? "Mismatch" : "Checking…"
                  }
                />
              </span>
            </summary>
            <div className="status-disclosure-body">
              <AsyncBoundary
                status={served.status}
                error={served.error}
                data={served.data}
                onRetry={served.reload}
                stale={served.stale}
                updatedAt={served.updatedAt}
              >
                <KeyValueList
                  items={[
                    {
                      term: "Admin UI contract version",
                      value: __CONTRACT_VERSION__,
                    },
                    {
                      term: "Admin UI contract SHA-256",
                      value: <span className="mono-block">{__CONTRACT_SHA256__}</span>,
                    },
                    { term: "Served title", value: servedInfo?.title ?? "Unavailable" },
                    {
                      term: "Served version",
                      value: servedInfo?.version ?? "Unavailable",
                    },
                    {
                      term: "Served path count",
                      value: servedInfo?.paths ?? "Unavailable",
                    },
                    {
                      term: "Served SHA-256",
                      value: hashError ? (
                        hashError
                      ) : servedHash ? (
                        <span className="mono-block">{servedHash}</span>
                      ) : (
                        "Computing…"
                      ),
                    },
                    {
                      term: "Consistency",
                      value:
                        !served.data || servedHash === null ? (
                          <StatusPill tone="neutral" label="Not determined" />
                        ) : hashMatches && versionMatches ? (
                          <StatusPill
                            tone="success"
                            label="Admin UI and API contract match"
                          />
                        ) : (
                          <StatusPill tone="danger" label="Contract mismatch" />
                        ),
                    },
                  ]}
                />
              </AsyncBoundary>
            </div>
          </details>

          <details className="status-disclosure">
            <summary>
              <span className="status-disclosure-title">
                <IconChevronRight
                  size={15}
                  className="status-disclosure-chevron"
                  aria-hidden="true"
                />
                API capabilities
              </span>
              {session.capabilities ? (
                <span className="status-disclosure-meta">
                  API v{session.capabilities.apiVersion}
                </span>
              ) : null}
            </summary>
            <div className="status-disclosure-body">
              {session.capabilities ? (
                <KeyValueList
                  items={[
                    { term: "API version", value: session.capabilities.apiVersion },
                    {
                      term: "Authentication",
                      value: session.capabilities.authentication.join(", "),
                    },
                    { term: "Max page size", value: session.capabilities.maxPageSize },
                    {
                      term: "Max artwork image",
                      value:
                        session.capabilities.maxArtworkBytes === undefined
                          ? "Not reported"
                          : formatBinaryBytes(session.capabilities.maxArtworkBytes),
                    },
                    {
                      term: "Range streaming",
                      value: session.capabilities.rangeStreaming ? "Yes" : "No",
                    },
                    {
                      term: "Stream validator",
                      value: session.capabilities.streamValidator,
                    },
                    {
                      term: "Play policy revision",
                      value: session.capabilities.playPolicyRevision,
                    },
                    {
                      term: "Minimum played",
                      value: `${session.capabilities.playMinimumPlayedMs} ms`,
                    },
                    {
                      term: "Minimum fraction",
                      value: `${session.capabilities.playMinimumFractionBasisPoints} basis points`,
                    },
                  ]}
                />
              ) : (
                <p className="muted-block">
                  Capabilities are unavailable because the session could not be
                  verified.
                </p>
              )}
            </div>
          </details>

          <details className="status-disclosure">
            <summary>
              <span className="status-disclosure-title">
                <IconChevronRight
                  size={15}
                  className="status-disclosure-chevron"
                  aria-hidden="true"
                />
                Raw metrics
              </span>
              <span className="status-disclosure-meta">
                {metrics.updatedAt
                  ? `Refreshed ${formatTime(metrics.updatedAt)}`
                  : null}
              </span>
            </summary>
            <div className="status-disclosure-body stack-sm">
              <AsyncBoundary
                status={metrics.status}
                error={metrics.error}
                data={metrics.data}
                onRetry={metrics.reload}
                stale={metrics.stale}
                updatedAt={metrics.updatedAt}
              >
                {metrics.data ? (
                  <>
                    <div className="row-between">
                      <span className="muted-block">
                        Process, build and readiness Prometheus sample
                      </span>
                      <Button
                        icon={<IconDownload size={15} />}
                        onClick={() =>
                          downloadText("melodee-metrics.txt", metrics.data!)
                        }
                      >
                        Download metrics
                      </Button>
                    </div>
                    <pre
                      className="json-panel"
                      tabIndex={0}
                      aria-label="Bounded metrics preview"
                    >
                      {metrics.data.split("\n").slice(0, 40).join("\n")}
                      {metrics.data.split("\n").length > 40 ? "\n…" : ""}
                    </pre>
                  </>
                ) : null}
              </AsyncBoundary>
            </div>
          </details>
        </div>
      </div>
    </>
  );
}
