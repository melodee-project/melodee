import { useSearchParams } from "react-router";
import {
  IconAlertTriangle,
  IconBell,
  IconRefresh,
  IconSend,
} from "@tabler/icons-react";
import { listNotificationDeliveries, testNotification } from "../../api/endpoints";
import type { NotificationDelivery } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import {
  PageHeader,
  Panel,
  Notice,
  StatusPill,
  KeyValueList,
} from "../../design-system/layout";
import {
  AsyncBoundary,
  ForbiddenState,
  MutationError,
  EmptyState,
} from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button, LinkButton } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import { formatDateTime, humanizeToken } from "../../shared/format";
import { deliveryStatus, severityTone } from "../../shared/status";

const COLUMNS: ReadonlyArray<Column<NotificationDelivery>> = [
  {
    key: "event",
    header: "Event",
    render: (delivery) => (
      <span className="row-strong">{humanizeToken(delivery.eventKind)}</span>
    ),
  },
  {
    key: "severity",
    header: "Severity",
    render: (delivery) => (
      <StatusPill
        tone={severityTone(delivery.severity)}
        label={humanizeToken(delivery.severity)}
      />
    ),
  },
  {
    key: "channel",
    header: "Channel",
    render: (delivery) => humanizeToken(delivery.channel),
  },
  {
    key: "state",
    header: "State",
    render: (delivery) => {
      const status = deliveryStatus(delivery.state);
      return (
        <StatusPill tone={status.tone} label={status.label} tooltip={status.tooltip} />
      );
    },
  },
  {
    key: "attempts",
    header: "Attempts",
    numeric: true,
    render: (delivery) => delivery.attempts,
  },
  {
    key: "occurrences",
    header: "Occurrences",
    numeric: true,
    render: (delivery) => delivery.occurrences,
  },
  {
    key: "created",
    header: "Created",
    render: (delivery) => formatDateTime(delivery.createdAtMs),
  },
  {
    key: "sent",
    header: "Sent",
    render: (delivery) => (delivery.sentAtMs ? formatDateTime(delivery.sentAtMs) : "—"),
  },
  {
    key: "error",
    header: "Last error class",
    render: (delivery) => delivery.lastErrorClass ?? "—",
  },
];

export function NotificationDeliveriesPage() {
  usePageTitle("Notification Deliveries");
  const capabilities = useCapabilities();
  const jobsDenied = capabilities.check("admin_jobs") === "denied";
  const [params, setParams] = useSearchParams();
  const testOpen = params.get("action") === "test";
  const deliveries = useApiResource(
    (signal) => listNotificationDeliveries(25, signal),
    "notification-deliveries",
  );
  const test = useMutation(() => testNotification());
  const { notify } = useToast();

  return (
    <>
      <PageHeader
        title="Notification Deliveries"
        description="Monitor bounded delivery records and test the configured notification channel. Telegram is the core channel; webhooks are deferred."
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={deliveries.reload}
              pending={deliveries.refreshing}
            >
              Refresh
            </Button>
            <LinkButton to="/settings/notifications">My preferences</LinkButton>
            <Button
              icon={<IconSend size={15} />}
              onClick={() => {
                const next = new URLSearchParams(params);
                next.set("action", "test");
                setParams(next, { replace: true });
              }}
              disabled={jobsDenied}
            >
              Test channel
            </Button>
          </>
        }
      />
      <Notice
        tone="info"
        icon={<IconBell size={16} />}
        title="Delivery state, not message content"
      >
        Rows show server delivery state and summary. There is no operation to send
        arbitrary text or retry an individual delivery. A test is queued and reported as
        queued until the server completes it.
      </Notice>
      {jobsDenied ? (
        <ForbiddenState capability="admin_jobs" retry={deliveries.reload} />
      ) : (
        <Panel title="Recent deliveries" icon={<IconBell size={17} />} flush>
          <AsyncBoundary
            status={deliveries.status}
            error={deliveries.error}
            data={deliveries.data}
            onRetry={deliveries.reload}
            isEmpty={
              (deliveries.data?.length ?? 0) === 0 && deliveries.status === "ready"
            }
            emptyTitle="No deliveries"
            emptyBody="The API returned no bounded notification delivery records."
            forbiddenCapability="admin_jobs"
            stale={deliveries.stale}
            updatedAt={deliveries.updatedAt}
          >
            <DataTable
              rows={deliveries.data ?? []}
              columns={COLUMNS}
              rowKey={(delivery) => delivery.id}
              caption="Notification delivery records"
              minWidth={1100}
              empty={<EmptyState title="No deliveries" />}
            />
          </AsyncBoundary>
        </Panel>
      )}
      <div className="grid2" style={{ marginTop: 14 }}>
        <Panel title="Channel">
          <KeyValueList
            items={[
              { term: "Core channel", value: "Telegram" },
              {
                term: "Additional record channels",
                value: "in_app, email, telegram (from returned rows)",
              },
              { term: "Webhooks", value: "Deferred / not in contract" },
              { term: "Limit", value: "Only the documented limit parameter is sent" },
            ]}
          />
        </Panel>
        <Panel title="Retry policy">
          <p className="muted-block">
            Delivery retry is server-side. This page does not expose a per-delivery
            retry, arbitrary message send or channel-secret editor because the pinned
            contract does not publish them.
          </p>
        </Panel>
      </div>

      <ConfirmDialog
        opened={testOpen}
        title="Send a test notification"
        intro="Queue a bounded test event for the configured delivery channel. Success is not assumed until the API confirms the queue response; delivery itself may complete later."
        confirmLabel="Queue test notification"
        pending={test.pending}
        error={test.error}
        onCancel={() => {
          const next = new URLSearchParams(params);
          next.delete("action");
          setParams(next, { replace: true });
          test.reset();
        }}
        onConfirm={async () => {
          const result = await test.run();
          if (result) {
            notify({
              tone: "success",
              title: result.queued
                ? "Test notification queued"
                : "Test request returned",
              message: "Re-read deliveries to see the resulting record.",
            });
            const next = new URLSearchParams(params);
            next.delete("action");
            setParams(next, { replace: true });
            deliveries.reload();
          }
        }}
      >
        <Notice
          tone="warning"
          icon={<IconAlertTriangle size={16} />}
          title="Queued is not delivered"
        >
          The server response reports whether a test was queued. A redacted failure
          class is shown in delivery rows; this UI never claims delivery from the queue
          acknowledgement.
        </Notice>
      </ConfirmDialog>
      {test.error ? (
        <MutationError error={test.error} onReRead={deliveries.reload} />
      ) : null}
    </>
  );
}
