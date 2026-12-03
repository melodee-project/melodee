import { useState } from "react";
import { Select, TextInput } from "@mantine/core";
import { IconDeviceDesktop, IconKey, IconPlus, IconRefresh } from "@tabler/icons-react";
import {
  createCompatibilityCredential,
  listCompatibilityCredentials,
  revokeCompatibilityCredential,
} from "../../api/endpoints";
import type {
  CompatibilityCredential,
  CompatibilityCredentialCreated,
  CompatibilityProtocol,
} from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import { PageHeader, Panel, Notice, StatusPill } from "../../design-system/layout";
import {
  AsyncBoundary,
  MutationError,
  EmptyState,
} from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import { SecretReveal } from "../../design-system/Disclosure";
import { formatDateTime } from "../../shared/format";

const PROTOCOL_LABEL: Record<string, string> = {
  subsonic: "OpenSubsonic",
  jellyfin: "Jellyfin",
};

const COLUMNS = (
  onRevoke: (credential: CompatibilityCredential) => void,
): ReadonlyArray<Column<CompatibilityCredential>> => [
  {
    key: "label",
    header: "Label",
    render: (credential) => <span className="row-strong">{credential.label}</span>,
  },
  {
    key: "protocol",
    header: "Protocol",
    render: (credential) => PROTOCOL_LABEL[credential.protocol] ?? credential.protocol,
  },
  {
    key: "created",
    header: "Created",
    render: (credential) => formatDateTime(credential.createdAtMillis),
  },
  {
    key: "used",
    header: "Last used",
    render: (credential) =>
      credential.lastUsedMillis ? formatDateTime(credential.lastUsedMillis) : "Never",
  },
  {
    key: "state",
    header: "State",
    render: (credential) =>
      credential.revoked ? (
        <StatusPill tone="neutral" label="Revoked" />
      ) : (
        <StatusPill tone="success" label="Active" />
      ),
  },
  {
    key: "action",
    header: <span className="visually-hidden">Action</span>,
    render: (credential) =>
      credential.revoked ? null : (
        <Button compact variant="danger" onClick={() => onRevoke(credential)}>
          Revoke
        </Button>
      ),
  },
];

export function CompatibilityCredentialsPage() {
  usePageTitle("Compatibility Credentials");
  const [protocol, setProtocol] = useState<CompatibilityProtocol | null>(null);
  const [label, setLabel] = useState("");
  const [created, setCreated] = useState<CompatibilityCredentialCreated | null>(null);
  const [revokeTarget, setRevokeTarget] = useState<CompatibilityCredential | null>(
    null,
  );
  const credentials = useApiResource(
    (signal) => listCompatibilityCredentials(protocol, signal),
    `compat-credentials:${protocol ?? "all"}`,
  );
  const create = useMutation(
    (input: { protocol: CompatibilityProtocol; label: string }) =>
      createCompatibilityCredential(input.protocol, input.label),
  );
  const revoke = useMutation((id: string) => revokeCompatibilityCredential(id));
  const { notify } = useToast();
  const [createProtocol, setCreateProtocol] =
    useState<CompatibilityProtocol>("subsonic");

  return (
    <>
      <PageHeader
        title="Compatibility Credentials"
        description="Manage per-device OpenSubsonic and Jellyfin credentials for your account. The secret is shown once; Melodee keeps only a non-reversible verification value."
        actions={
          <Button
            icon={<IconRefresh size={15} />}
            onClick={credentials.reload}
            pending={credentials.refreshing}
          >
            Refresh
          </Button>
        }
      />
      <Notice tone="info" icon={<IconKey size={16} />} title="One-time secret">
        A newly created credential returns a username and secret exactly once. They are
        held only in this component's memory and are cleared on dismissal. They are
        never placed in a URL, browser storage, analytics or logs.
      </Notice>
      {created ? (
        <SecretReveal
          title="Compatibility credential issued"
          value={`username: ${created.username}\nsecret: ${created.secret}`}
          hint={`Protocol: ${PROTOCOL_LABEL[created.protocol] ?? created.protocol} · Label: ${created.label}`}
          onDismiss={() => setCreated(null)}
        />
      ) : null}
      <div className="split">
        <Panel
          title="Credentials"
          icon={<IconDeviceDesktop size={17} />}
          actions={
            <Select
              size="xs"
              aria-label="Filter by protocol"
              value={protocol}
              onChange={(value) =>
                setProtocol((value as CompatibilityProtocol) ?? null)
              }
              data={[
                { value: "", label: "All protocols" },
                { value: "subsonic", label: "OpenSubsonic" },
                { value: "jellyfin", label: "Jellyfin" },
              ]}
              allowDeselect={false}
            />
          }
          flush
        >
          <AsyncBoundary
            status={credentials.status}
            error={credentials.error}
            data={credentials.data}
            onRetry={credentials.reload}
            isEmpty={
              (credentials.data?.length ?? 0) === 0 && credentials.status === "ready"
            }
            emptyTitle="No compatibility credentials"
            emptyBody="Create a per-device credential below. It is not a protocol enable/disable setting."
            stale={credentials.stale}
            updatedAt={credentials.updatedAt}
          >
            <DataTable
              rows={credentials.data ?? []}
              columns={COLUMNS(setRevokeTarget)}
              rowKey={(credential) => credential.id}
              caption="Per-device compatibility credentials"
              minWidth={780}
              empty={<EmptyState title="No compatibility credentials" />}
            />
          </AsyncBoundary>
        </Panel>
        <Panel title="Create credential" icon={<IconPlus size={17} />}>
          <div className="field">
            <label htmlFor="compat-protocol">Protocol</label>
            <Select
              id="compat-protocol"
              data={[
                { value: "subsonic", label: "OpenSubsonic" },
                { value: "jellyfin", label: "Jellyfin" },
              ]}
              value={createProtocol}
              onChange={(value) =>
                setCreateProtocol(value === "jellyfin" ? "jellyfin" : "subsonic")
              }
              allowDeselect={false}
            />
            <small>OpenSubsonic devices connect with the “subsonic” protocol.</small>
          </div>
          <div className="field">
            <label htmlFor="compat-label">
              Device label <span className="field-required">*</span>
            </label>
            <TextInput
              id="compat-label"
              value={label}
              onChange={(event) => setLabel(event.currentTarget.value)}
              maxLength={200}
              placeholder="e.g. Living room streamer"
            />
          </div>
          {create.error ? <MutationError error={create.error} /> : null}
          <div className="button-row">
            <Button
              variant="primary"
              icon={<IconPlus size={15} />}
              pending={create.pending}
              onClick={async () => {
                if (label.trim().length < 2) return;
                const result = await create.run({
                  protocol: createProtocol,
                  label: label.trim(),
                });
                if (result) {
                  setCreated(result);
                  setLabel("");
                  notify({
                    tone: "success",
                    title: "Compatibility credential created",
                  });
                  credentials.reload();
                }
              }}
            >
              Create credential
            </Button>
          </div>
          <p className="form-note">
            No protocol enable/disable setting or server secret is edited here.
          </p>
        </Panel>
      </div>

      <ConfirmDialog
        opened={revokeTarget !== null}
        title="Revoke compatibility credential"
        intro="Immediately revoke this exact credential. Existing clients using it will stop authenticating."
        entity={{
          label: "Credential",
          value: revokeTarget?.id ?? "",
          detail: revokeTarget
            ? `${PROTOCOL_LABEL[revokeTarget.protocol] ?? revokeTarget.protocol} · ${revokeTarget.label}`
            : undefined,
        }}
        requirePhrase="REVOKE"
        confirmLabel="Revoke credential"
        destructive
        pending={revoke.pending}
        error={revoke.error}
        onCancel={() => {
          setRevokeTarget(null);
          revoke.reset();
        }}
        onConfirm={async () => {
          if (!revokeTarget) return;
          const result = await revoke.run(revokeTarget.id);
          if (result !== null) {
            notify({ tone: "success", title: "Compatibility credential revoked" });
            setRevokeTarget(null);
            credentials.reload();
          }
        }}
        onResolveConflict={() => {
          credentials.reload();
          setRevokeTarget(null);
        }}
      />
    </>
  );
}
