import { useEffect, useState } from "react";
import { useLocation, useNavigate } from "react-router";
import { IconKey, IconPlus, IconRefresh } from "@tabler/icons-react";
import { listAutomationTokens } from "../../api/endpoints";
import type { AutomationToken, AutomationTokenIssued } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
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
import { SecretReveal } from "../../design-system/Disclosure";
import { formatDateTime } from "../../shared/format";

const SCOPES: Record<string, string> = {
  "catalog.read": "Catalog read",
  "catalog.favorite.write": "Favorites write",
  "playback.report": "Playback reporting",
  "reporting.read": "Reporting read",
  "operations.read": "Operations read",
  "operations.write": "Operations write",
  "catalog.admin.read": "Catalog admin read",
  "catalog.admin.write": "Catalog admin write",
};

const COLUMNS = (): ReadonlyArray<Column<AutomationToken>> => [
  {
    key: "name",
    header: "Name",
    render: (token) => <span className="row-strong">{token.name}</span>,
  },
  { key: "purpose", header: "Purpose", render: (token) => token.purpose },
  {
    key: "scopes",
    header: "Scopes",
    render: (token) =>
      token.scopes.map((scope) => SCOPES[scope] ?? scope).join(", ") || "None",
  },
  {
    key: "expires",
    header: "Expires",
    render: (token) => formatDateTime(token.expiresAtMillis),
  },
  {
    key: "used",
    header: "Last used",
    render: (token) =>
      token.lastUsedAtMillis ? formatDateTime(token.lastUsedAtMillis) : "Never",
  },
  {
    key: "state",
    header: "State",
    render: (token) =>
      token.revoked ? (
        <StatusPill tone="neutral" label="Revoked" />
      ) : token.expiresAtMillis <= Date.now() ? (
        <StatusPill tone="warning" label="Expired" />
      ) : (
        <StatusPill tone="success" label="Active" />
      ),
  },
  {
    key: "action",
    header: <span className="visually-hidden">Action</span>,
    render: (token) =>
      token.revoked ? null : (
        <LinkButton
          to={`/integrations/credentials/${token.id}?action=revoke`}
          variant="danger"
        >
          Revoke
        </LinkButton>
      ),
  },
];

export function AutomationCredentialsPage() {
  usePageTitle("Automation Credentials");
  const location = useLocation();
  const navigate = useNavigate();
  const stateIssued =
    (location.state as { issued?: AutomationTokenIssued } | null)?.issued ?? null;
  const [issued, setIssued] = useState<AutomationTokenIssued | null>(stateIssued);
  const tokens = useApiResource(
    (signal) => listAutomationTokens(signal),
    "automation-tokens",
  );

  // Remove the one-time secret from history state immediately. A refresh then
  // cannot restore the issued credential.
  useEffect(() => {
    if (stateIssued) {
      navigate("/integrations/automation?state=issued", { replace: true, state: null });
    }
  }, [stateIssued, navigate]);

  return (
    <>
      <PageHeader
        title="Automation Credentials"
        description="Issue and revoke scoped Personal Access Tokens (PATs) for scripts, CLI automation, and AI agents. The raw token is returned once and never stored by this UI."
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={tokens.reload}
              pending={tokens.refreshing}
            >
              Refresh
            </Button>
            <LinkButton
              to="/integrations/automation/new"
              variant="primary"
              icon={<IconPlus size={15} />}
            >
              Issue credential
            </LinkButton>
          </>
        }
      />
      <Notice
        tone="warning"
        icon={<IconKey size={16} />}
        title="One-time secret, no bearer storage"
      >
        The issued token is shown once in memory. It is never written to local/session
        storage, a URL, logs or analytics. The UI uses the browser cookie session and
        cannot mint a token beyond the account's capabilities and the exact scope enum.
      </Notice>
      {issued ? (
        <SecretReveal
          title="Automation credential issued"
          value={issued.token}
          hint={`Scopes: ${issued.scopes.map((scope) => SCOPES[scope] ?? scope).join(", ")} · Expires ${formatDateTime(issued.expiresAtMillis)}`}
          onDismiss={() => {
            setIssued(null);
            navigate("/integrations/automation", { replace: true });
          }}
        />
      ) : location.search.includes("state=issued") ? (
        <Notice tone="info" title="The one-time secret is not available">
          An issued credential secret cannot be restored after dismissal, navigation or
          refresh. If it was lost, issue a new credential and revoke the old one.
        </Notice>
      ) : null}
      <div className="split">
        <Panel title="Credentials" icon={<IconKey size={17} />} flush>
          <AsyncBoundary
            status={tokens.status}
            error={tokens.error}
            data={tokens.data}
            onRetry={tokens.reload}
            isEmpty={(tokens.data?.length ?? 0) === 0 && tokens.status === "ready"}
            emptyTitle="No automation credentials"
            emptyBody="No caller-owned automation token was returned."
            stale={tokens.stale}
            updatedAt={tokens.updatedAt}
          >
            <DataTable
              rows={tokens.data ?? []}
              columns={COLUMNS()}
              rowKey={(token) => token.id}
              caption="Caller-owned automation credentials"
              minWidth={980}
              empty={<EmptyState title="No automation credentials" />}
            />
          </AsyncBoundary>
        </Panel>
        <div className="stack">
          <Panel title="Scope semantics">
            <KeyValueList
              items={Object.entries(SCOPES).map(([scope, label]) => ({
                term: scope,
                value: label,
              }))}
            />
            <p className="muted-block">
              Credential scopes are distinct from account capabilities. A token can
              never exceed the account's grants. No blanket admin scope is offered.
            </p>
          </Panel>
          <Panel title="Revocation">
            <p className="muted-block">
              Revoke identifies the exact credential. The confirmation does not send an
              invented reason or extra body because the contract defines none.
            </p>
            <LinkButton to="/access/compatibility">
              Compatibility credentials
            </LinkButton>
          </Panel>
        </div>
      </div>
      <p className="subtle tiny">
        {tokens.data?.length ?? 0} credential(s) returned. Expiry is displayed in local
        time; the exact epoch milliseconds are sent at issue time.
      </p>
    </>
  );
}
