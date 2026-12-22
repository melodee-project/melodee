import { useEffect, useMemo, useState } from "react";
import {
  IconActivity,
  IconAlertTriangle,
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
  const health = useApiResource((signal) => getHealth(signal), "system-health");
  const readiness = useApiResource(
    (signal) => getReadiness(signal),
    "system-readiness",
  );
  const metrics = useApiResource((signal) => getMetrics(signal), "system-metrics");
  const served = useApiResource(
    (signal) => getServedOpenApi(signal),
    "system-served-contract",
  );
  const [servedHash, setServedHash] = useState<string | null>(null);
  const [hashError, setHashError] = useState<string | null>(null);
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

  return (
    <>
      <PageHeader
        title="System Status"
        description="Current readiness, service health and deployment consistency, with bounded diagnostics below. Liveness is not readiness."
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
              pending={health.refreshing}
            >
              Refresh
            </Button>
            <LinkButton to="/reports/catalog">Reports</LinkButton>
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
      <Panel title="Database and storage readiness">
        <AsyncBoundary
          status={readiness.status}
          error={readiness.error}
          data={readiness.data}
          onRetry={readiness.reload}
          stale={readiness.stale}
          updatedAt={readiness.updatedAt}
        >
          <KeyValueList
            items={[
              {
                term: "Overall",
                value: (
                  <StatusPill
                    tone={readiness.data?.status === "ready" ? "success" : "warning"}
                    label={readiness.data?.status ?? "unknown"}
                  />
                ),
              },
              { term: "Database", value: databaseState },
              { term: "Storage", value: storageState },
            ]}
          />
          {storageState !== "ok" ? (
            <Notice tone="warning" title="Storage is not ready">
              Diagnostics stay available while storage is missing. Check that the
              configured library path is mounted, readable by the service account, and
              registered with the supported storage setup command. Never create a
              replacement directory in place of a missing NAS mount.
            </Notice>
          ) : null}
        </AsyncBoundary>
      </Panel>
      <Notice
        tone="warning"
        icon={<IconAlertTriangle size={16} />}
        title="No restart or update controls"
      >
        The pinned contract publishes no server restart, update, backup or
        configuration-mutation operation. Those controls are intentionally absent rather
        than stubbed. For unified server logs, open{" "}
        <LinkButton to="/system/logs">View Logs</LinkButton>.
      </Notice>
      <div className="grid2">
        <Panel title="Liveness" icon={<IconActivity size={17} />}>
          <AsyncBoundary
            status={health.status}
            error={health.error}
            data={health.data}
            onRetry={health.reload}
            stale={health.stale}
            updatedAt={health.updatedAt}
          >
            {health.data ? (
              <KeyValueList
                items={[
                  {
                    term: "Status",
                    value: (
                      <StatusPill
                        tone={health.data.status === "ok" ? "success" : "neutral"}
                        label={
                          health.data.status === "ok" ? "Healthy" : health.data.status
                        }
                        tooltip="Liveness only; not a readiness or audit signal"
                      />
                    ),
                  },
                  { term: "Service", value: health.data.service },
                  { term: "Server version", value: health.data.version },
                  {
                    term: "Last checked",
                    value: health.updatedAt ? formatDateTime(health.updatedAt) : "—",
                  },
                  {
                    term: "Readiness",
                    value: "Not exposed by this screen; liveness ≠ readiness",
                  },
                  {
                    term: "Uptime",
                    value: health.data?.startedAtMillis
                      ? (formatUptime(health.data.startedAtMillis) ?? "Unavailable")
                      : "Unavailable",
                  },
                ]}
              />
            ) : null}
          </AsyncBoundary>
        </Panel>

        <Panel title="Service capabilities" icon={<IconServer size={17} />}>
          {session.capabilities ? (
            <KeyValueList
              items={[
                { term: "API version", value: session.capabilities.apiVersion },
                { term: "Server version", value: session.capabilities.serverVersion },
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
              Capabilities are unavailable because the session could not be verified.
            </p>
          )}
        </Panel>
      </div>

      <div className="grid2" style={{ marginTop: 14 }}>
        <Panel title="Authentication methods" icon={<IconShieldCheck size={17} />}>
          {auth ? (
            <>
              <KeyValueList
                items={[
                  {
                    term: "Magic link",
                    value: auth.magicLink.enabled ? "Enabled" : "Disabled",
                  },
                  {
                    term: "Recovery",
                    value: auth.recovery.enabled ? "Enabled" : "Disabled",
                  },
                  {
                    term: "Passkey",
                    value: auth.passkey.enabled ? "Enabled" : "Disabled",
                  },
                  {
                    term: "Google",
                    value: auth.google.enabled ? "Enabled" : "Disabled",
                  },
                  {
                    term: "Browser sessions",
                    value: auth.browserSessions ? "Enabled" : "Disabled",
                  },
                  { term: "Bootstrap", value: auth.bootstrap },
                ]}
              />
              <p className="muted-block">
                Sign-in, device consent and recent-auth step-up are handled by the
                separately served Melodee Auth UI. The admin application never renders a
                credential form.
              </p>
            </>
          ) : (
            <p className="muted-block">
              Authentication capability discovery was unavailable.
            </p>
          )}
        </Panel>

        <Panel title="Contract consistency" icon={<IconServer size={17} />}>
          <AsyncBoundary
            status={served.status}
            error={served.error}
            data={served.data}
            onRetry={served.reload}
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
                { term: "Served version", value: servedInfo?.version ?? "Unavailable" },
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
            <p className="muted-block">
              This compares two revisions of the same contract: the Admin UI's vendored
              copy (fixed when this build was produced) and the OpenAPI document served
              by the running API. A mismatch is not an API health failure; it means the
              Admin UI image and the API were built from different contract revisions.
              Rebuild and redeploy the Admin UI from the API's contract revision to
              clear it. This is a deployment consistency check, not a compatibility
              claim.
            </p>
          </AsyncBoundary>
        </Panel>
      </div>

      <Panel
        title="Bounded metrics"
        icon={<IconActivity size={17} />}
        actions={
          metrics.data ? (
            <Button
              icon={<IconDownload size={15} />}
              onClick={() => downloadText("melodee-metrics.txt", metrics.data!)}
            >
              Download metrics
            </Button>
          ) : null
        }
        className="stack-md"
      >
        <AsyncBoundary
          status={metrics.status}
          error={metrics.error}
          data={metrics.data}
          onRetry={metrics.reload}
        >
          {metrics.data ? (
            <>
              <pre
                className="json-panel"
                tabIndex={0}
                aria-label="Bounded metrics preview"
              >
                {metrics.data.split("\n").slice(0, 40).join("\n")}
                {metrics.data.split("\n").length > 40 ? "\n…" : ""}
              </pre>
              <p className="muted-block">
                Process/build/readiness facts only. This is not an audit log, uptime
                guarantee or historical activity feed. Refreshed{" "}
                {metrics.updatedAt ? formatTime(metrics.updatedAt) : "—"}.
              </p>
            </>
          ) : null}
        </AsyncBoundary>
      </Panel>

      <div className="stack" style={{ marginTop: 14 }}>
        <Panel title="Version information">
          <KeyValueList
            items={[
              { term: "Admin UI version", value: __APP_VERSION__ },
              { term: "Supported API contract", value: __SUPPORTED_API_CONTRACT__ },
              {
                term: "Source revision",
                value: <span className="mono-block">{__SOURCE_REVISION__}</span>,
              },
              { term: "Design system", value: "Melodee Operations 1.0.0" },
            ]}
          />
        </Panel>
        <p className="subtle tiny">
          No environment or latency is inferred. Uptime is derived from the
          server-reported process start time. Server version strings are displayed
          exactly as returned.
        </p>
      </div>
    </>
  );
}
