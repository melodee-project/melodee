import { useState } from "react";
import { useSearchParams } from "react-router";
import {
  IconAlertTriangle,
  IconDeviceDesktop,
  IconExternalLink,
  IconLogout,
  IconRefresh,
} from "@tabler/icons-react";
import { listSessions, revokeOtherSessions, revokeSession } from "../../api/endpoints";
import type { AccountSession } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useSession } from "../session/SessionProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import { authUi } from "../../app/auth-ui";
import {
  PageHeader,
  Panel,
  Notice,
  StatusPill,
  KeyValueList,
} from "../../design-system/layout";
import { AsyncBoundary, EmptyState } from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button, LinkButton } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import { formatDateTime } from "../../shared/format";

const COLUMNS = (
  onRevoke: (session: AccountSession) => void,
  onSignOut: () => void,
): ReadonlyArray<Column<AccountSession>> => [
  {
    key: "id",
    header: "Session",
    render: (session) => (
      <span className="id-cell">
        {session.id.slice(0, 8)}
        {session.current ? <span className="row-sub">This session</span> : null}
      </span>
    ),
  },
  { key: "method", header: "Method", render: (session) => session.method },
  {
    key: "issued",
    header: "Issued",
    render: (session) => formatDateTime(session.issuedAtMillis),
  },
  {
    key: "rotate",
    header: "Refresh by",
    render: (session) => formatDateTime(session.rotateAtMillis),
  },
  {
    key: "expiry",
    header: "Expires",
    render: (session) => formatDateTime(session.absoluteExpiryMillis),
  },
  {
    key: "current",
    header: "Current",
    render: (session) =>
      session.current ? (
        <StatusPill tone="primary" label="This session" />
      ) : (
        <span className="subtle">No</span>
      ),
  },
  {
    key: "action",
    header: <span className="visually-hidden">Action</span>,
    render: (session) =>
      session.current ? (
        <Button compact icon={<IconLogout size={14} />} onClick={onSignOut}>
          Sign out
        </Button>
      ) : (
        <Button compact variant="danger" onClick={() => onRevoke(session)}>
          Revoke
        </Button>
      ),
  },
];

export function DevicesPage() {
  usePageTitle("Devices & Sessions");
  const sessionContext = useSession();
  const [params, setParams] = useSearchParams();
  const sessions = useApiResource((signal) => listSessions(signal), "my-sessions");
  const [target, setTarget] = useState<AccountSession | null>(() => {
    const id = params.get("session");
    return id ? (sessions.data?.find((session) => session.id === id) ?? null) : null;
  });
  const [revokeAllOpen, setRevokeAllOpen] = useState(
    params.get("action") === "revoke-all",
  );
  const sessionMutation = useMutation((id: string) => revokeSession(id));
  const othersMutation = useMutation(() => revokeOtherSessions());
  const { notify } = useToast();

  const openRevoke = (session: AccountSession) => {
    setTarget(session);
    const next = new URLSearchParams(params);
    next.set("action", "revoke");
    next.set("session", session.id);
    setParams(next, { replace: true });
  };
  const closeDialogs = () => {
    setTarget(null);
    setRevokeAllOpen(false);
    sessionMutation.reset();
    othersMutation.reset();
    const next = new URLSearchParams(params);
    next.delete("action");
    next.delete("session");
    setParams(next, { replace: true });
  };

  return (
    <>
      <PageHeader
        title="Devices & Sessions"
        description="Manage your own interactive sessions. Device consent and approval belong to the separately served Melodee Auth UI."
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={sessions.reload}
              pending={sessions.refreshing}
            >
              Refresh
            </Button>
            <a className="btn" href={authUi.device}>
              Device consent (Auth UI)
              <IconExternalLink size={14} aria-hidden="true" />
            </a>
          </>
        }
      />
      <Notice
        tone="info"
        icon={<IconDeviceDesktop size={16} />}
        title="Caller-owned sessions only"
      >
        This page lists only the signed-in caller's sessions. There is no admin-wide
        device or pending-approval list. Session tokens are never displayed. Revoking
        another session identifies its exact public id; signing out this session uses
        the documented logout.
      </Notice>
      <div className="toolbar">
        <Button variant="danger" onClick={() => setRevokeAllOpen(true)}>
          Revoke all other sessions
        </Button>
        <LinkButton to="/settings/notifications">Notification preferences</LinkButton>
        <LinkButton to="/access/compatibility">Compatibility credentials</LinkButton>
      </div>
      <Panel title="Your sessions" icon={<IconDeviceDesktop size={17} />} flush>
        <AsyncBoundary
          status={sessions.status}
          error={sessions.error}
          data={sessions.data}
          onRetry={sessions.reload}
          isEmpty={(sessions.data?.length ?? 0) === 0 && sessions.status === "ready"}
          emptyTitle="No sessions"
          emptyBody="The API returned no caller-owned sessions."
          loadingLabel="Loading sessions"
          stale={sessions.stale}
          updatedAt={sessions.updatedAt}
        >
          <DataTable
            rows={sessions.data ?? []}
            columns={COLUMNS(openRevoke, async () => {
              // The application boundary replaces the document with the Auth UI
              // once the API session is cleared.
              await sessionContext.signOut();
            })}
            rowKey={(session) => session.id}
            caption="Caller-owned interactive sessions"
            minWidth={900}
            empty={<EmptyState title="No sessions" />}
          />
        </AsyncBoundary>
      </Panel>
      <div className="grid2" style={{ marginTop: 14 }}>
        <Panel title="Current session">
          {sessions.data?.find((session) => session.current) ? (
            (() => {
              const current = sessions.data!.find((session) => session.current)!;
              return (
                <KeyValueList
                  items={[
                    {
                      term: "Session id",
                      value: <span className="mono-block">{current.id}</span>,
                    },
                    { term: "Method", value: current.method },
                    { term: "Issued", value: formatDateTime(current.issuedAtMillis) },
                    {
                      term: "Refresh by",
                      value: formatDateTime(current.rotateAtMillis),
                    },
                    {
                      term: "Absolute expiry",
                      value: formatDateTime(current.absoluteExpiryMillis),
                    },
                  ]}
                />
              );
            })()
          ) : (
            <p className="muted-block">No current session flag was returned.</p>
          )}
        </Panel>
        <Panel title="Cookies and CSRF">
          <p className="muted-block">
            The browser session is an HttpOnly API-owned cookie. This application never
            receives or stores a bearer token. Unsafe requests include the same-origin
            CSRF header. Signing out revokes the session through the API and clears the
            local session state.
          </p>
        </Panel>
      </div>

      <ConfirmDialog
        opened={target !== null}
        title="Revoke this session"
        intro="Invalidate exactly this caller-owned session. The session id is sent, not a token value."
        entity={{
          label: "Session",
          value: target?.id ?? "",
          detail: target
            ? `${target.method} · issued ${formatDateTime(target.issuedAtMillis)}`
            : undefined,
        }}
        requirePhrase={target?.id.slice(0, 8)}
        confirmLabel="Revoke session"
        destructive
        pending={sessionMutation.pending}
        error={sessionMutation.error}
        onCancel={closeDialogs}
        onConfirm={async () => {
          if (!target) return;
          const result = await sessionMutation.run(target.id);
          if (result !== null) {
            notify({ tone: "success", title: "Session revoked" });
            closeDialogs();
            sessions.reload();
          }
        }}
        onResolveConflict={() => {
          sessions.reload();
          closeDialogs();
        }}
      />

      <ConfirmDialog
        opened={revokeAllOpen}
        title="Revoke all other sessions"
        intro="Invalidate every other session family for your account while keeping this session."
        consequence="Other devices will need to authenticate again."
        requirePhrase="REVOKE"
        confirmLabel="Revoke other sessions"
        destructive
        pending={othersMutation.pending}
        error={othersMutation.error}
        onCancel={closeDialogs}
        onConfirm={async () => {
          const result = await othersMutation.run();
          if (result !== null) {
            notify({
              tone: "success",
              title: "Other sessions revoked",
              message: "Re-read the session list to confirm.",
            });
            closeDialogs();
            sessions.reload();
          }
        }}
      />
      {params.get("action") === "revoke" && !target ? (
        <Notice
          tone="warning"
          icon={<IconAlertTriangle size={16} />}
          title="Select a session"
        >
          The revoke action requires an exact session id. Choose a non-current session
          row.
        </Notice>
      ) : null}
    </>
  );
}
