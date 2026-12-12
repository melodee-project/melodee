import { useState } from "react";
import { useParams, useSearchParams } from "react-router";
import {
  IconAlertTriangle,
  IconKey,
  IconRefresh,
  IconShield,
  IconUsers,
} from "@tabler/icons-react";
import {
  getAdminAccount,
  grantAdminAccountCapability,
  revokeAdminAccountCapability,
  revokeAdminAccountSessions,
  setAdminAccountStatus,
} from "../../api/endpoints";
import type { AccountCapability, AdminAccount } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { authReauthUrl } from "../../app/auth-ui";
import { adminContinuation } from "../../shared/return-to";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import {
  PageHeader,
  Panel,
  Notice,
  KeyValueList,
  StatusPill,
} from "../../design-system/layout";
import { AsyncBoundary, ForbiddenState } from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button, LinkButton } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import { formatCount, formatDateTime } from "../../shared/format";
import { AccountAvatarPanel, AccountProfilePanel } from "./AccountProfilePanel";
import { SignInInvitationPanel } from "./SignInInvitationPanel";
import {
  accountStatus,
  CAPABILITY_LABELS,
  CAPABILITY_NAMES,
} from "../../shared/status";

type Dialog =
  | { kind: "status"; status: "active" | "disabled" }
  | { kind: "sessions" }
  | { kind: "capability"; capability: AccountCapability; action: "grant" | "revoke" }
  | null;

const CAPABILITY_COLUMNS = (
  account: AdminAccount,
  onAction: (capability: AccountCapability, action: "grant" | "revoke") => void,
): ReadonlyArray<Column<AccountCapability>> => [
  {
    key: "name",
    header: "Capability",
    render: (capability) => (
      <span className="row-strong">{CAPABILITY_LABELS[capability] ?? capability}</span>
    ),
  },
  {
    key: "id",
    header: "Identifier",
    render: (capability) => <span className="mono">{capability}</span>,
  },
  {
    key: "granted",
    header: "Granted",
    render: (capability) =>
      account.capabilities.includes(capability) ? (
        <StatusPill tone="success" label="Granted" />
      ) : (
        <StatusPill tone="neutral" label="Not granted" />
      ),
  },
  {
    key: "action",
    header: <span className="visually-hidden">Action</span>,
    render: (capability) =>
      account.capabilities.includes(capability) ? (
        <Button compact variant="danger" onClick={() => onAction(capability, "revoke")}>
          Revoke
        </Button>
      ) : (
        <Button compact onClick={() => onAction(capability, "grant")}>
          Grant
        </Button>
      ),
  },
];

export function AccountDetailPage() {
  const { accountId = "" } = useParams();
  const [params, setParams] = useSearchParams();
  usePageTitle("Account detail");
  const capabilities = useCapabilities();
  const accountsDenied = capabilities.check("admin_accounts") === "denied";
  const account = useApiResource(
    (signal) => getAdminAccount(accountId, signal),
    `account:${accountId}`,
  );
  const [dialog, setDialog] = useState<Dialog>(() => {
    const action = params.get("action");
    if (action === "disable") return { kind: "status", status: "disabled" };
    if (action === "enable") return { kind: "status", status: "active" };
    if (action === "revoke-sessions") return { kind: "sessions" };
    return null;
  });
  const statusMutation = useMutation((status: "active" | "disabled") =>
    setAdminAccountStatus(accountId, status),
  );
  const sessionMutation = useMutation(() => revokeAdminAccountSessions(accountId));
  const capabilityMutation = useMutation(
    (input: { capability: AccountCapability; action: "grant" | "revoke" }) =>
      input.action === "grant"
        ? grantAdminAccountCapability(accountId, input.capability)
        : revokeAdminAccountCapability(accountId, input.capability),
  );
  const { notify } = useToast();

  const closeDialog = () => {
    setDialog(null);
    statusMutation.reset();
    sessionMutation.reset();
    capabilityMutation.reset();
    if (params.get("action")) {
      const next = new URLSearchParams(params);
      next.delete("action");
      setParams(next, { replace: true });
    }
  };

  const activeDialog =
    dialog?.kind === "status"
      ? {
          title:
            dialog.status === "disabled"
              ? "Disable this account"
              : "Enable this account",
          intro:
            dialog.status === "disabled"
              ? "Disabling revokes every session family and immediately invalidates automation credentials belonging to the account."
              : "Enabling restores the account's ability to authenticate. Existing capabilities are unchanged.",
          phrase: dialog.status === "disabled" ? "DISABLE" : undefined,
          confirm: dialog.status === "disabled" ? "Disable account" : "Enable account",
          destructive: dialog.status === "disabled",
          pending: statusMutation.pending,
          error: statusMutation.error,
          onConfirm: async () => {
            const result = await statusMutation.run(dialog.status);
            if (result) {
              notify({
                tone: "success",
                title: `Account ${result.status === "disabled" ? "disabled" : "enabled"}`,
              });
              closeDialog();
              account.reload();
            }
          },
        }
      : dialog?.kind === "sessions"
        ? {
            title: "Revoke every session family",
            intro:
              "This invalidates all interactive sessions for the account. It does not disable the account or change capabilities.",
            phrase: "REVOKE",
            confirm: "Revoke all sessions",
            destructive: true,
            pending: sessionMutation.pending,
            error: sessionMutation.error,
            onConfirm: async () => {
              const result = await sessionMutation.run();
              if (result) {
                notify({
                  tone: "success",
                  title: "Sessions revoked",
                  message: `${result.revoked} family/families revoked.`,
                });
                closeDialog();
                account.reload();
              }
            },
          }
        : dialog?.kind === "capability"
          ? {
              title: `${dialog.action === "grant" ? "Grant" : "Revoke"} ${CAPABILITY_LABELS[dialog.capability] ?? dialog.capability}`,
              intro:
                dialog.action === "grant"
                  ? "The grant is idempotent. It expands what the server permits for this account; the UI is not the authorization boundary."
                  : "Revoking removes the capability from the account. Removing the last admin_accounts grant is rejected by the server.",
              phrase:
                dialog.action === "revoke" ? `REVOKE ${dialog.capability}` : undefined,
              confirm:
                dialog.action === "grant" ? "Grant capability" : "Revoke capability",
              destructive: dialog.action === "revoke",
              pending: capabilityMutation.pending,
              error: capabilityMutation.error,
              onConfirm: async () => {
                const result = await capabilityMutation.run({
                  capability: dialog.capability,
                  action: dialog.action,
                });
                if (result !== null) {
                  notify({
                    tone: "success",
                    title: `Capability ${dialog.action === "grant" ? "granted" : "revoked"}`,
                  });
                  closeDialog();
                  account.reload();
                }
              },
            }
          : null;

  return (
    <>
      <PageHeader
        title={account.data?.displayName ?? "Account detail"}
        eyebrow="Users & Access"
        description={<span className="mono">{accountId}</span>}
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={account.reload}
              pending={account.refreshing}
            >
              Refresh
            </Button>
            <LinkButton to={`/access/accounts/${accountId}/profile`}>
              View profile
            </LinkButton>
            <LinkButton to="/access/accounts">Back to Accounts</LinkButton>
          </>
        }
      />
      <Notice
        tone="warning"
        icon={<IconAlertTriangle size={16} />}
        title="Self-change and last-administrator guards"
      >
        The server rejects changing your own status and removing the last
        account-administrator capability. The UI shows those errors as conflicts; it
        does not assume the guard exists client-side.
      </Notice>
      {accountsDenied ? (
        <ForbiddenState capability="admin_accounts" retry={account.reload} />
      ) : (
        <AsyncBoundary
          status={account.status}
          error={account.error}
          data={account.data}
          onRetry={account.reload}
          forbiddenCapability="admin_accounts"
          stale={account.stale}
          updatedAt={account.updatedAt}
        >
          {account.data ? (
            <div className="split">
              <div className="stack">
                <Panel title="Lifecycle" icon={<IconUsers size={17} />}>
                  <KeyValueList
                    items={[
                      {
                        term: "Status",
                        value: <StatusPill {...accountStatus(account.data.status)} />,
                      },
                      {
                        term: "Created",
                        value: formatDateTime(account.data.createdAtMillis),
                      },
                      {
                        term: "Active sessions",
                        value: formatCount(account.data.activeSessions),
                      },
                      {
                        term: "Verified contacts",
                        value: formatCount(account.data.verifiedContacts),
                      },
                      { term: "Passkeys", value: formatCount(account.data.passkeys) },
                      {
                        term: "Account id",
                        value: <span className="mono-block">{account.data.id}</span>,
                      },
                    ]}
                  />
                  <div className="button-row" style={{ marginTop: 12 }}>
                    {account.data.status === "active" ? (
                      <Button
                        variant="danger"
                        onClick={() =>
                          setDialog({ kind: "status", status: "disabled" })
                        }
                      >
                        Disable account
                      </Button>
                    ) : (
                      <Button
                        onClick={() => setDialog({ kind: "status", status: "active" })}
                      >
                        Enable account
                      </Button>
                    )}
                    <Button
                      variant="danger"
                      icon={<IconKey size={15} />}
                      onClick={() => setDialog({ kind: "sessions" })}
                    >
                      Revoke all sessions
                    </Button>
                  </div>
                </Panel>

                <SignInInvitationPanel
                  account={account.data}
                  disabledReason={
                    accountsDenied
                      ? "The server reports that this account lacks admin_accounts."
                      : undefined
                  }
                  onChanged={account.reload}
                />

                <AccountProfilePanel
                  account={account.data}
                  disabledReason={
                    accountsDenied
                      ? "The server reports that this account lacks admin_accounts."
                      : undefined
                  }
                  onSaved={account.reload}
                />

                <AccountAvatarPanel
                  account={account.data}
                  disabledReason={
                    accountsDenied
                      ? "The server reports that this account lacks admin_accounts."
                      : undefined
                  }
                  onChanged={account.reload}
                />

                <Panel
                  title="Administrative capabilities"
                  icon={<IconShield size={17} />}
                  flush
                >
                  <DataTable
                    rows={[...CAPABILITY_NAMES]}
                    columns={CAPABILITY_COLUMNS(account.data, (capability, action) =>
                      setDialog({ kind: "capability", capability, action }),
                    )}
                    rowKey={(capability) => capability}
                    caption="Capability grants for this account"
                    minWidth={720}
                  />
                </Panel>
                <Notice
                  tone="info"
                  title="Provider access does not unlock provider screens"
                >
                  Provider permissions are recorded on the account, but the provider
                  circuit screens are controlled by Catalog editing. Granting provider
                  access alone does not enable those actions.
                </Notice>
              </div>
              <div className="stack">
                <Panel title="Guard rails">
                  <p className="muted-block">
                    Disabling an account revokes sessions and invalidates automation
                    credentials. It does not delete catalog records or listener state.
                  </p>
                  <p className="muted-block">
                    Self status changes and last-administrator revocation are rejected
                    by the server with a conflict. Re-read the account after any
                    conflict.
                  </p>
                </Panel>
                <Panel title="Related">
                  <div className="stack-sm">
                    <LinkButton to="/access/devices">My sessions</LinkButton>
                    <LinkButton to="/integrations/automation">
                      My automation credentials
                    </LinkButton>
                    <LinkButton to="/reports/catalog">Catalog report</LinkButton>
                  </div>
                </Panel>
              </div>
            </div>
          ) : null}
        </AsyncBoundary>
      )}

      <ConfirmDialog
        opened={activeDialog !== null}
        title={activeDialog?.title ?? ""}
        intro={activeDialog?.intro}
        entity={{
          label: "Account",
          value: accountId,
          detail: account.data?.displayName,
        }}
        requirePhrase={activeDialog?.phrase}
        confirmLabel={activeDialog?.confirm ?? "Confirm"}
        destructive={activeDialog?.destructive}
        pending={activeDialog?.pending}
        error={activeDialog?.error}
        onCancel={closeDialog}
        onConfirm={async () => {
          await activeDialog?.onConfirm();
        }}
        onResolveConflict={() => {
          account.reload();
          closeDialog();
        }}
        onReauthenticate={() => {
          window.location.assign(
            authReauthUrl(adminContinuation(`/access/accounts/${accountId}`)),
          );
        }}
      />
    </>
  );
}
