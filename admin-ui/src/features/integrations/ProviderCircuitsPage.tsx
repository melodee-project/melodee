import { useState } from "react";
import { IconActivity, IconRefresh } from "@tabler/icons-react";
import { listProviderCircuits, resetProviderCircuit } from "../../api/endpoints";
import type { ProviderCircuit } from "../../api/types";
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
import { formatDateTime } from "../../shared/format";
import { circuitStatus } from "../../shared/status";

const COLUMNS = (
  onReset: (circuit: ProviderCircuit) => void,
  now: number,
): ReadonlyArray<Column<ProviderCircuit>> => [
  {
    key: "host",
    header: "Provider host",
    render: (circuit) => <span className="mono row-strong">{circuit.host}</span>,
  },
  {
    key: "failures",
    header: "Consecutive failures",
    numeric: true,
    render: (circuit) => circuit.consecutiveFailures,
  },
  {
    key: "state",
    header: "Circuit",
    render: (circuit) => {
      const status = circuitStatus(circuit.openedUntilMs ?? null, now);
      return (
        <StatusPill tone={status.tone} label={status.label} tooltip={status.tooltip} />
      );
    },
  },
  {
    key: "until",
    header: "Open until",
    render: (circuit) =>
      circuit.openedUntilMs ? formatDateTime(circuit.openedUntilMs) : "—",
  },
  {
    key: "action",
    header: <span className="visually-hidden">Action</span>,
    render: (circuit) => (
      <Button
        compact
        onClick={() => onReset(circuit)}
        aria-label={`Reset ${circuit.host} circuit`}
      >
        Reset
      </Button>
    ),
  },
];

export function ProviderCircuitsPage() {
  usePageTitle("Provider Circuits");
  const capabilities = useCapabilities();
  const catalogDenied = capabilities.check("admin_catalog") === "denied";
  const circuits = useApiResource(
    (signal) => listProviderCircuits(signal),
    "provider-circuits",
  );
  const [target, setTarget] = useState<ProviderCircuit | null>(null);
  const reset = useMutation((host: string) => resetProviderCircuit(host));
  const { notify } = useToast();
  const [now] = useState(() => Date.now());

  return (
    <>
      <PageHeader
        title="Provider Circuits"
        description="Inspect circuit-breaker state and explicitly reset a provider circuit. Hosts and failure counts are server-returned."
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={circuits.reload}
              pending={circuits.refreshing}
            >
              Refresh
            </Button>
            <LinkButton to="/reports/providers">Provider report</LinkButton>
          </>
        }
      />
      <Notice
        tone="info"
        icon={<IconActivity size={16} />}
        title="Provider circuit capability"
      >
        Provider circuit operations require <span className="mono">admin_catalog</span>.
        The <span className="mono">admin_providers</span> capability exists in the
        account registry but has no enforcing operation in API 1.0.0. This page does not
        add arbitrary hosts, provider credentials or budget controls.
      </Notice>
      {catalogDenied ? (
        <ForbiddenState capability="admin_catalog" retry={circuits.reload} />
      ) : (
        <Panel title="Circuits" icon={<IconActivity size={17} />} flush>
          <AsyncBoundary
            status={circuits.status}
            error={circuits.error}
            data={circuits.data}
            onRetry={circuits.reload}
            isEmpty={(circuits.data?.length ?? 0) === 0 && circuits.status === "ready"}
            emptyTitle="No provider circuits"
            emptyBody="No provider circuit record was returned."
            forbiddenCapability="admin_catalog"
            stale={circuits.stale}
            updatedAt={circuits.updatedAt}
          >
            <DataTable
              rows={circuits.data ?? []}
              columns={COLUMNS(setTarget, now)}
              rowKey={(circuit) => circuit.host}
              caption="Provider circuit-breaker records"
              minWidth={760}
              empty={<EmptyState title="No provider circuits" />}
            />
          </AsyncBoundary>
        </Panel>
      )}
      {reset.error ? (
        <MutationError error={reset.error} onReRead={circuits.reload} />
      ) : null}
      <div className="grid2" style={{ marginTop: 14 }}>
        <Panel title="Reset semantics">
          <p className="muted-block">
            A reset clears the circuit for the exact returned host. It does not verify
            provider credentials or guarantee that subsequent requests succeed.
            Confirmation requires the exact host string.
          </p>
        </Panel>
        <Panel title="Provider boundary">
          <KeyValueList
            items={[
              { term: "Operation", value: "adminResetProviderCircuit" },
              { term: "Path", value: "/api/v1/admin/providers/circuits/{host}" },
              { term: "Capability", value: "admin_catalog" },
              { term: "Body", value: "None" },
            ]}
          />
        </Panel>
      </div>

      <ConfirmDialog
        opened={target !== null}
        title="Reset provider circuit"
        intro="Clear the circuit-breaker record for this exact host. The server confirms the reset; the UI does not claim the provider is healthy."
        entity={{
          label: "Host",
          value: target?.host ?? "",
          detail: target
            ? `${target.consecutiveFailures} consecutive failure(s)`
            : undefined,
        }}
        requirePhrase={target?.host}
        confirmLabel="Reset circuit"
        destructive
        pending={reset.pending}
        error={reset.error}
        onCancel={() => {
          setTarget(null);
          reset.reset();
        }}
        onConfirm={async () => {
          if (!target) return;
          const result = await reset.run(target.host);
          if (result !== null) {
            notify({
              tone: "success",
              title: "Provider circuit reset",
              message: target.host,
            });
            setTarget(null);
            circuits.reload();
          }
        }}
        onResolveConflict={circuits.reload}
      />
    </>
  );
}
