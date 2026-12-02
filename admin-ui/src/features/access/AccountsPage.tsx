import { useState } from "react";
import { NavLink, useNavigate } from "react-router";
import { IconPlus, IconRefresh, IconSearch, IconUsers } from "@tabler/icons-react";
import { getAdminAccount, listAdminAccounts } from "../../api/endpoints";
import type { AdminAccount } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useListNavigation } from "../../shared/useListNavigation";
import { usePageTitle } from "../../shared/usePageTitle";
import { formatCount, formatDateTime } from "../../shared/format";
import {
  PageHeader,
  Panel,
  StatusPill,
  KeyValueList,
  Notice,
} from "../../design-system/layout";
import { AsyncBoundary, EmptyState } from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { CursorFooter } from "../../design-system/Pagination";
import { Button, LinkButton } from "../../design-system/Button";
import { accountStatus, CAPABILITY_LABELS } from "../../shared/status";

const COLUMNS: ReadonlyArray<Column<AdminAccount>> = [
  {
    key: "name",
    header: "Account",
    render: (account) => (
      <NavLink to={`/access/accounts/${account.id}`} className="row-strong">
        {account.displayName}
      </NavLink>
    ),
  },
  {
    key: "status",
    header: "Status",
    render: (account) => {
      const status = accountStatus(account.status);
      return (
        <StatusPill tone={status.tone} label={status.label} tooltip={status.tooltip} />
      );
    },
  },
  {
    key: "sessions",
    header: "Active sessions",
    numeric: true,
    render: (account) => formatCount(account.activeSessions),
  },
  {
    key: "contacts",
    header: "Verified contacts",
    numeric: true,
    render: (account) => formatCount(account.verifiedContacts),
  },
  {
    key: "passkeys",
    header: "Passkeys",
    numeric: true,
    render: (account) => formatCount(account.passkeys),
  },
  {
    key: "capabilities",
    header: "Capabilities",
    render: (account) =>
      account.capabilities.length > 0
        ? account.capabilities
            .map((capability) => CAPABILITY_LABELS[capability] ?? capability)
            .join(", ")
        : "None",
  },
  {
    key: "id",
    header: "Account id",
    render: (account) => <span className="id-cell">{account.id}</span>,
  },
];

export function AccountsPage() {
  usePageTitle("Users & Access · Accounts");
  const navigate = useNavigate();
  const navigation = useListNavigation(50);
  const [queryDraft, setQueryDraft] = useState(navigation.params.get("q") ?? "");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const q = navigation.params.get("q") ?? "";
  const accounts = useApiResource(
    (signal) => listAdminAccounts(navigation.limit, navigation.cursor, q, signal),
    `accounts:${navigation.limit}:${navigation.cursor ?? ""}:${q}`,
  );
  const selected =
    (accounts.data?.items ?? []).find((account) => account.id === selectedId) ?? null;
  const detail = useApiResource(
    (signal) => getAdminAccount(selectedId ?? "", signal),
    `account-detail:${selectedId ?? "none"}`,
    { enabled: Boolean(selectedId) },
  );

  return (
    <>
      <PageHeader
        title="Users & Access"
        description="Manage account lifecycle, administrative capabilities and one-time account provisioning. Provisioning is server-authoritative and capability-gated."
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={accounts.reload}
              pending={accounts.refreshing}
            >
              Refresh
            </Button>
            <LinkButton to="/access/accounts/invite" icon={<IconPlus size={15} />}>
              Provision account
            </LinkButton>
            <LinkButton to="/access/compatibility">
              Compatibility credentials
            </LinkButton>
            <LinkButton to="/access/devices">My sessions</LinkButton>
          </>
        }
      />
      <Notice tone="info" title="Capabilities are not roles">
        Capability grants are the server's administrative vocabulary. This inventory
        does not invent role labels, and no blanket “make administrator” control exists.
      </Notice>
      <div className="toolbar">
        <form
          className="local-filter"
          role="search"
          onSubmit={(event) => {
            event.preventDefault();
            navigation.setFilter("q", queryDraft.trim() || null);
          }}
        >
          <IconSearch size={15} aria-hidden="true" />
          <span className="visually-hidden">Search accounts by display name</span>
          <input
            value={queryDraft}
            onChange={(event) => setQueryDraft(event.target.value)}
            placeholder="Search accounts by display name"
            aria-label="Search accounts by display name"
          />
          <Button type="submit">Search</Button>
          {q ? (
            <Button
              variant="ghost"
              onClick={() => {
                setQueryDraft("");
                navigation.setFilter("q", null);
              }}
            >
              Clear
            </Button>
          ) : null}
        </form>
        <span className="filter-count">Server query: {q || "none"}</span>
      </div>

      <div className="split">
        <Panel title="Accounts" icon={<IconUsers size={17} />} flush>
          <AsyncBoundary
            status={accounts.status}
            error={accounts.error}
            data={accounts.data}
            onRetry={accounts.reload}
            isEmpty={
              (accounts.data?.items.length ?? 0) === 0 && accounts.status === "ready"
            }
            emptyTitle="No accounts"
            emptyBody={
              q ? `No account matched “${q}”.` : "The API returned no accounts."
            }
            forbiddenCapability="admin_accounts"
            stale={accounts.stale}
            updatedAt={accounts.updatedAt}
          >
            <DataTable
              rows={accounts.data?.items ?? []}
              columns={COLUMNS}
              rowKey={(account) => account.id}
              caption="Administrative account lifecycle inventory"
              selectedKey={selectedId}
              onSelect={(account) => setSelectedId(account.id)}
              onOpen={(account) => navigate(`/access/accounts/${account.id}`)}
              minWidth={1000}
              empty={<EmptyState title="No accounts" />}
              footer={
                <CursorFooter
                  pageSize={navigation.limit}
                  onPageSize={navigation.setLimit}
                  hasPrevious={navigation.hasPrevious}
                  hasNext={Boolean(accounts.data?.nextCursor)}
                  onPrevious={navigation.previous}
                  onNext={() => {
                    const next = accounts.data?.nextCursor;
                    if (next) navigation.next(next);
                  }}
                  busy={accounts.refreshing}
                  shown={accounts.data?.items.length ?? 0}
                  coverage="Showing this page only"
                />
              }
            />
          </AsyncBoundary>
        </Panel>
        <Panel title="Account inspector" className="inspector">
          {selected ? (
            <>
              <div className="detail-hero">
                <div>
                  <h2>{selected.displayName}</h2>
                  <div className="hero-meta">
                    <StatusPill {...accountStatus(selected.status)} />
                    <span className="mono">{selected.id}</span>
                  </div>
                </div>
              </div>
              <AsyncBoundary
                status={detail.status}
                error={detail.error}
                data={detail.data}
                onRetry={detail.reload}
              >
                {detail.data ? (
                  <KeyValueList
                    items={[
                      {
                        term: "Created",
                        value: formatDateTime(detail.data.createdAtMillis),
                      },
                      {
                        term: "Capabilities",
                        value:
                          detail.data.capabilities.length > 0
                            ? detail.data.capabilities
                                .map(
                                  (capability) =>
                                    CAPABILITY_LABELS[capability] ?? capability,
                                )
                                .join(", ")
                            : "None",
                      },
                      {
                        term: "Active sessions",
                        value: formatCount(detail.data.activeSessions),
                      },
                      {
                        term: "Verified contacts",
                        value: formatCount(detail.data.verifiedContacts),
                      },
                      { term: "Passkeys", value: formatCount(detail.data.passkeys) },
                    ]}
                  />
                ) : null}
              </AsyncBoundary>
              <div className="inspector-actions">
                <LinkButton to={`/access/accounts/${selected.id}`} variant="primary">
                  Open account
                </LinkButton>
                <LinkButton to={`/access/accounts/${selected.id}?action=disable`}>
                  Disable
                </LinkButton>
              </div>
            </>
          ) : (
            <div className="inspector-empty">
              Select an account to inspect its lifecycle metadata.
            </div>
          )}
        </Panel>
      </div>
      <p className="subtle tiny">
        Responses intentionally exclude contact addresses, token digests, protected
        object paths and listener state. Account creation is not offered because no such
        operation is published.
      </p>
    </>
  );
}
