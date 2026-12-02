import {
  IconAlertTriangle,
  IconCheck,
  IconMail,
  IconRefresh,
  IconServer,
} from "@tabler/icons-react";
import { getAuthMailDiagnostics } from "../../api/endpoints";
import type { AuthMailDiagnostics } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import {
  PageHeader,
  Panel,
  Notice,
  StatusPill,
  KeyValueList,
} from "../../design-system/layout";
import { AsyncBoundary, ForbiddenState } from "../../design-system/AsyncBoundary";
import { Button } from "../../design-system/Button";
import { formatDateTime } from "../../shared/format";

type Tone = "neutral" | "success" | "warning" | "danger" | "info";

function stateTone(state: AuthMailDiagnostics["state"]): Tone {
  switch (state) {
    case "healthy":
      return "success";
    case "degraded":
      return "danger";
    case "unconfigured":
      return "warning";
    default:
      return "neutral";
  }
}

function stateLabel(health: AuthMailDiagnostics): string {
  if (health.state === "degraded" && health.stale) return "Degraded (stale record)";
  switch (health.state) {
    case "healthy":
      return "Healthy";
    case "degraded":
      return "Degraded";
    case "unconfigured":
      return "Not configured";
    default:
      return "Awaiting first delivery";
  }
}

function Guidance({ health }: { health: AuthMailDiagnostics }) {
  if (!health.configured) {
    return (
      <Notice
        tone="warning"
        icon={<IconAlertTriangle size={16} />}
        title="Authentication email is not configured"
      >
        Sign-in and recovery links cannot be delivered. Configure the API SMTP host,
        port, sender, TLS mode and credentials in the server environment, restart the
        API, then request a sign-in link to confirm delivery. Public sign-in and
        recovery responses stay generic either way.
      </Notice>
    );
  }
  if (health.state === "unknown") {
    return (
      <Notice
        tone="info"
        icon={<IconMail size={16} />}
        title="No authentication email recorded yet"
      >
        Delivery health becomes visible after the first magic-link, recovery or
        verification email is attempted. Request a sign-in link for a controlled account
        to establish a baseline.
      </Notice>
    );
  }
  if (health.degraded) {
    return (
      <Notice
        tone={health.stale ? "warning" : "danger"}
        icon={<IconAlertTriangle size={16} />}
        title={
          health.stale
            ? "Last recorded failure is stale"
            : "Authentication email delivery is failing"
        }
      >
        {health.stale
          ? "The last failure is older than the staleness threshold, so it may no longer describe the current relay. Request a new sign-in link to re-test."
          : "Check the configured SMTP host, port, TLS mode and credentials, then inspect the service logs for this reason code. Request a new sign-in link to re-test."}{" "}
        A successful delivery clears the degraded state and records a fresh success
        timestamp. This page never shows recipient addresses, links, tokens or relay
        credentials.
      </Notice>
    );
  }
  return (
    <Notice
      tone="success"
      icon={<IconCheck size={16} />}
      title="Authentication email delivery is healthy"
    >
      The most recent recorded delivery succeeded. Earlier failures remain shown for
      context but no longer mark the channel degraded.
    </Notice>
  );
}

export function MailDiagnosticsPage() {
  usePageTitle("Authentication Mail");
  const capabilities = useCapabilities();
  const denied = capabilities.check("admin_accounts") === "denied";
  const health = useApiResource(
    (signal) => getAuthMailDiagnostics(signal),
    "auth-mail-diagnostics",
  );

  return (
    <>
      <PageHeader
        title="Authentication Mail"
        description="Bounded, redacted delivery health for magic-link, recovery and contact-verification email. Requires the admin_accounts capability."
        actions={
          <Button
            icon={<IconRefresh size={15} />}
            onClick={health.reload}
            pending={health.refreshing}
          >
            Refresh
          </Button>
        }
      />
      <Notice tone="info" icon={<IconServer size={16} />} title="Operator view only">
        Public sign-in and recovery responses never reveal whether a recipient exists or
        whether delivery succeeded. This view stores one state row with timestamps and a
        stable reason code — never an address, one-time link, token or credential.
      </Notice>
      {denied ? (
        <ForbiddenState capability="admin_accounts" retry={health.reload} />
      ) : (
        <Panel title="Delivery health" icon={<IconMail size={17} />}>
          <AsyncBoundary
            status={health.status}
            error={health.error}
            data={health.data}
            onRetry={health.reload}
            forbiddenCapability="admin_accounts"
            stale={health.stale}
            updatedAt={health.updatedAt}
          >
            {health.data ? (
              <>
                <KeyValueList
                  items={[
                    {
                      term: "State",
                      value: (
                        <StatusPill
                          tone={stateTone(health.data.state)}
                          label={stateLabel(health.data)}
                        />
                      ),
                    },
                    {
                      term: "Delivery configured",
                      value: health.data.configured ? "Yes" : "No",
                    },
                    {
                      term: "Last success",
                      value:
                        health.data.lastSuccessAtMillis === null
                          ? "Never recorded"
                          : formatDateTime(health.data.lastSuccessAtMillis),
                    },
                    {
                      term: "Last failure",
                      value:
                        health.data.lastFailureAtMillis === null
                          ? "Never recorded"
                          : formatDateTime(health.data.lastFailureAtMillis),
                    },
                    {
                      term: "Failure reason code",
                      value: health.data.lastFailureReason ?? "—",
                    },
                    {
                      term: "Failed delivery purpose",
                      value: health.data.lastFailureOperation ?? "—",
                    },
                    {
                      term: "Stale threshold",
                      value: `${Math.round(health.data.staleAfterMs / 60_000)} minutes`,
                    },
                  ]}
                />
                <div style={{ marginTop: 14 }}>
                  <Guidance health={health.data} />
                </div>
              </>
            ) : null}
          </AsyncBoundary>
        </Panel>
      )}
    </>
  );
}
