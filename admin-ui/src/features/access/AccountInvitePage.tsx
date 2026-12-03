import { useState } from "react";
import { Link } from "react-router";
import { Checkbox, TextInput } from "@mantine/core";
import {
  IconAlertTriangle,
  IconKey,
  IconPlus,
  IconRefresh,
  IconUsers,
  IconX,
} from "@tabler/icons-react";
import {
  cancelAccountInvitation,
  createAccountInvitation,
  listAccountInvitations,
} from "../../api/endpoints";
import type { AccountCapability, AdminInvitationCreated } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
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
import {
  AsyncBoundary,
  ForbiddenState,
  MutationError,
} from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import { formatDateTime } from "../../shared/format";
import { CAPABILITY_LABELS } from "../../shared/status";
import { adminContinuation } from "../../shared/return-to";
import { authReauthUrl } from "../../app/auth-ui";

const CAPABILITIES: AccountCapability[] = [
  "admin_catalog",
  "admin_storage",
  "admin_reports",
  "admin_jobs",
  "admin_providers",
  "admin_accounts",
];

const DAYS = [
  { value: "24", label: "1 day" },
  { value: "168", label: "7 days" },
  { value: "720", label: "30 days" },
] as const;

const DEFAULT_EXPIRES_IN_HOURS = "168";

/**
 * A draft is remembered only when this page hands the operator to the Auth UI
 * for a recent-auth step-up. It contains no credential or token: just the
 * non-secret form values needed to finish the provisioning action afterwards.
 */
const INVITE_DRAFT_KEY = "melodee.admin.account-invite.draft";

type InviteDraft = {
  displayName: string;
  capabilities: AccountCapability[];
  expiresInHours: string;
};

function isDraftExpiry(value: string): boolean {
  return DAYS.some((option) => option.value === value);
}

/** Read and consume a reauthentication draft. Invalid or stale drafts are discarded. */
function takeInviteDraft(): InviteDraft | null {
  try {
    const raw = window.sessionStorage.getItem(INVITE_DRAFT_KEY);
    if (!raw) return null;
    window.sessionStorage.removeItem(INVITE_DRAFT_KEY);
    const parsed = JSON.parse(raw) as Partial<InviteDraft> & { handoff?: unknown };
    if (parsed.handoff !== true) return null;
    if (typeof parsed.displayName !== "string") return null;
    if (parsed.displayName.length > 200) return null;
    if (
      typeof parsed.expiresInHours !== "string" ||
      !isDraftExpiry(parsed.expiresInHours)
    ) {
      return null;
    }
    const capabilities = Array.isArray(parsed.capabilities)
      ? parsed.capabilities.filter((value): value is AccountCapability =>
          CAPABILITIES.includes(value as AccountCapability),
        )
      : [];
    return {
      displayName: parsed.displayName,
      capabilities,
      expiresInHours: parsed.expiresInHours,
    };
  } catch {
    return null;
  }
}

function saveInviteDraft(draft: InviteDraft): void {
  try {
    window.sessionStorage.setItem(
      INVITE_DRAFT_KEY,
      JSON.stringify({ ...draft, handoff: true }),
    );
  } catch {
    // A blocked session store still allows the Auth UI handoff; only the draft
    // convenience is lost, never a credential.
  }
}

function clearInviteDraft(): void {
  try {
    window.sessionStorage.removeItem(INVITE_DRAFT_KEY);
  } catch {
    // Nothing to clear.
  }
}

function invitationStatusTone(status: string) {
  switch (status) {
    case "pending":
      return { tone: "warning" as const, label: "Pending" };
    case "consumed":
      return { tone: "success" as const, label: "Consumed" };
    case "expired":
      return { tone: "neutral" as const, label: "Expired" };
    default:
      return { tone: "danger" as const, label: "Cancelled" };
  }
}

export function AccountInvitePage() {
  usePageTitle("Users & Access · Provision account");
  const capabilities = useCapabilities();
  const accountsDenied = capabilities.check("admin_accounts") === "denied";
  const { notify } = useToast();
  const [restoredDraft] = useState<InviteDraft | null>(() => takeInviteDraft());
  const [displayName, setDisplayName] = useState(restoredDraft?.displayName ?? "");
  const [expiresInHours, setExpires] = useState(
    restoredDraft?.expiresInHours ?? DEFAULT_EXPIRES_IN_HOURS,
  );
  const [grant, setGrant] = useState<AccountCapability[]>(
    restoredDraft?.capabilities ?? [],
  );
  const [draftRestored, setDraftRestored] = useState(restoredDraft !== null);
  const [created, setCreated] = useState<AdminInvitationCreated | null>(null);
  const [cancelTarget, setCancelTarget] = useState<string | null>(null);

  const invitations = useApiResource(
    (signal) => listAccountInvitations(25, null, signal),
    "account-invitations",
    { enabled: !accountsDenied },
  );
  const create = useMutation(
    (input: {
      displayName: string;
      capabilities: AccountCapability[];
      expiresInHours: number;
    }) => createAccountInvitation(input),
  );
  const cancel = useMutation((invitationId: string) =>
    cancelAccountInvitation(invitationId),
  );

  const beginReauthentication = () => {
    saveInviteDraft({
      displayName: displayName.trim(),
      capabilities: grant,
      expiresInHours,
    });
    window.location.assign(authReauthUrl(adminContinuation("/access/accounts/invite")));
  };

  const invitationRows = invitations.data?.items ?? [];

  return (
    <>
      <PageHeader
        title="Provision an account"
        eyebrow="One-time enrollment"
        description="The server creates the account and its initial capability grants, then returns a one-time enrollment token exactly once. No shared password is created, stored or sent."
        actions={
          <>
            <LinkButton to="/access/accounts">Back to Accounts</LinkButton>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={invitations.reload}
              pending={invitations.refreshing}
            >
              Refresh
            </Button>
          </>
        }
      />

      {accountsDenied ? (
        <ForbiddenState capability="admin_accounts" retry={invitations.reload} />
      ) : (
        <div className="split">
          <div className="stack">
            <Panel title="New account" icon={<IconPlus size={17} />}>
              <div className="stack-sm">
                {draftRestored ? (
                  <Notice
                    tone="info"
                    title="Draft restored after identity confirmation"
                  >
                    Your display name, capability selection and invitation lifetime were
                    preserved across the recent-auth step-up. Review them, then create
                    the account. Nothing was submitted automatically.
                  </Notice>
                ) : null}
                <div className="field">
                  <label htmlFor="invite-name">
                    Display name <span className="field-required">*</span>
                  </label>
                  <TextInput
                    id="invite-name"
                    value={displayName}
                    maxLength={200}
                    onChange={(event) => setDisplayName(event.currentTarget.value)}
                    placeholder="Name shown in Melodee"
                  />
                  <small>
                    The name is not a credential. A duplicate active account name is
                    rejected without creating a second account.
                  </small>
                </div>
                <div className="field">
                  <label>Initial capabilities</label>
                  <div className="stack-sm">
                    {CAPABILITIES.map((capability) => (
                      <Checkbox
                        key={capability}
                        label={CAPABILITY_LABELS[capability] ?? capability}
                        checked={grant.includes(capability)}
                        onChange={(event) => {
                          const checked = event.currentTarget.checked;
                          setGrant((current) =>
                            checked
                              ? [...current, capability]
                              : current.filter((value) => value !== capability),
                          );
                        }}
                      />
                    ))}
                  </div>
                  <small>
                    Leave all unchecked to provision a listener with no administrative
                    route access. Grants are applied server-side at creation.
                  </small>
                </div>
                <div className="field">
                  <label htmlFor="invite-expiry">Invitation lifetime</label>
                  <select
                    id="invite-expiry"
                    value={expiresInHours}
                    onChange={(event) => setExpires(event.currentTarget.value)}
                  >
                    {DAYS.map((option) => (
                      <option key={option.value} value={option.value}>
                        {option.label}
                      </option>
                    ))}
                  </select>
                </div>
                {create.error ? (
                  <MutationError
                    error={create.error}
                    onReRead={invitations.reload}
                    onReauthenticate={beginReauthentication}
                  />
                ) : null}
                <div className="button-row">
                  <Button
                    variant="primary"
                    icon={<IconKey size={15} />}
                    pending={create.pending}
                    disabled={displayName.trim().length === 0}
                    onClick={async () => {
                      const result = await create.run({
                        displayName: displayName.trim(),
                        capabilities: grant,
                        expiresInHours: Number(expiresInHours),
                      });
                      if (result) {
                        setCreated(result);
                        setDisplayName("");
                        setGrant([]);
                        setDraftRestored(false);
                        clearInviteDraft();
                        notify({
                          tone: "success",
                          title: "Account provisioned",
                          message:
                            "Deliver the one-time token out of band. It is not shown again.",
                        });
                        invitations.reload();
                      }
                    }}
                  >
                    Create account and one-time token
                  </Button>
                  <span className="form-note">
                    The request is capability-gated and requires a recent authentication
                    (within five minutes). If the server asks you to confirm your
                    identity, your draft is preserved and you return here.
                  </span>
                </div>
                {created ? (
                  <Notice tone="warning" title="One-time enrollment token — shown once">
                    <p>
                      Give this token to the recipient through a trusted channel. It is
                      not stored in plain text and cannot be retrieved again.
                    </p>
                    <KeyValueList
                      items={[
                        {
                          term: "Account",
                          value: `${created.displayName} (${created.accountId})`,
                        },
                        {
                          term: "Token",
                          value: (
                            <span className="mono-block">
                              {created.enrollmentToken}
                            </span>
                          ),
                        },
                        {
                          term: "Auth UI path",
                          value: (
                            <span className="mono-block">{created.enrollmentPath}</span>
                          ),
                        },
                        {
                          term: "Expires",
                          value: formatDateTime(created.expiresAtMillis),
                        },
                      ]}
                    />
                    <p className="muted-block">
                      The recipient accepts the token once, then enrolls a passkey or a
                      verified contact with the existing sign-in methods.
                    </p>
                  </Notice>
                ) : null}
              </div>
            </Panel>
          </div>

          <div className="stack">
            <Panel
              title="Invitation lifecycle"
              icon={<IconUsers size={17} />}
              flush
              actions={
                <Link to="/access/accounts" className="btn ghost">
                  Accounts
                </Link>
              }
            >
              <AsyncBoundary
                status={invitations.status}
                error={invitations.error}
                data={invitations.data}
                onRetry={invitations.reload}
                isEmpty={invitationRows.length === 0 && invitations.status === "ready"}
                emptyTitle="No invitations"
                emptyBody="Provisioned accounts and their one-time invitations appear here."
                forbiddenCapability="admin_accounts"
                stale={invitations.stale}
                updatedAt={invitations.updatedAt}
              >
                <div className="stack-sm" style={{ padding: 12 }}>
                  {invitationRows.map((invitation) => {
                    const status = invitationStatusTone(invitation.status);
                    return (
                      <div className="listrow" key={invitation.id}>
                        <div className="grow">
                          <strong>{invitation.displayName}</strong>
                          <p>
                            {invitation.capabilities.length > 0
                              ? invitation.capabilities
                                  .map(
                                    (capability) =>
                                      CAPABILITY_LABELS[capability] ?? capability,
                                  )
                                  .join(", ")
                              : "Listener (no administrative capability)"}
                          </p>
                          <p>
                            Expires {formatDateTime(invitation.expiresAtMillis)} ·{" "}
                            {invitation.signInReady ? "Enrolled" : "Not enrolled"}
                          </p>
                        </div>
                        <div className="tail">
                          <StatusPill tone={status.tone} label={status.label} />
                          {invitation.status === "pending" ? (
                            <Button
                              variant="danger"
                              icon={<IconX size={14} />}
                              onClick={() => setCancelTarget(invitation.id)}
                            >
                              Cancel
                            </Button>
                          ) : null}
                        </div>
                      </div>
                    );
                  })}
                </div>
              </AsyncBoundary>
            </Panel>
            <Panel title="Lifecycle guarantees">
              <Notice tone="info" title="Consistent terminal states">
                <ul>
                  <li>Duplicate active account names return a conflict.</li>
                  <li>Expired tokens are rejected without changing the account.</li>
                  <li>A consumed token cannot be accepted twice.</li>
                  <li>
                    Cancelling disables the never-onboarded account; it is not left
                    signable.
                  </li>
                </ul>
              </Notice>
              {cancel.error ? (
                <MutationError error={cancel.error} onReRead={invitations.reload} />
              ) : null}
            </Panel>
          </div>
        </div>
      )}

      <ConfirmDialog
        opened={cancelTarget !== null}
        title="Cancel this invitation?"
        intro="The one-time token stops working immediately and the never-onboarded account is disabled. Existing consumed invitations are unaffected."
        entity={{ label: "Invitation", value: cancelTarget ?? "" }}
        confirmLabel="Cancel invitation"
        pending={cancel.pending}
        error={cancel.error}
        onCancel={() => {
          setCancelTarget(null);
          cancel.reset();
        }}
        onConfirm={async () => {
          if (!cancelTarget) return;
          const result = await cancel.run(cancelTarget);
          if (result !== null) {
            notify({
              tone: "success",
              title: "Invitation cancelled",
              message: "The token is no longer accepted.",
            });
            setCancelTarget(null);
            invitations.reload();
          }
        }}
        onResolveConflict={invitations.reload}
      />
      {invitations.error && invitationRows.length > 0 ? (
        <MutationError error={invitations.error} onReRead={invitations.reload} />
      ) : null}
      {accountsDenied ? (
        <Notice
          tone="warning"
          icon={<IconAlertTriangle size={16} />}
          title="Restricted"
        >
          The server reports that this account lacks admin_accounts.
        </Notice>
      ) : null}
    </>
  );
}
