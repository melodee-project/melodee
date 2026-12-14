import { useState } from "react";
import { useSearchParams } from "react-router";
import { Tabs } from "@mantine/core";
import { IconBell, IconCheck, IconInfoCircle, IconRefresh } from "@tabler/icons-react";
import {
  getNotificationSubscriptions,
  listInbox,
  markAllNotificationsRead,
  markNotificationRead,
  setNotificationSubscriptions,
} from "../../api/endpoints";
import type { InboxNotification, NotificationSubscription } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import {
  PageHeader,
  Panel,
  Notice,
  StatusPill,
  KeyValueList,
} from "../../design-system/layout";
import { AsyncBoundary, MutationError } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";
import { formatDateTime, humanizeToken } from "../../shared/format";
import { severityTone } from "../../shared/status";

const CHANNELS = ["in_app", "email", "telegram"] as const;
const SEVERITIES = ["info", "warning", "critical"] as const;

type Draft = NotificationSubscription[];

function SubscriptionForm({
  initial,
  onSaved,
}: {
  initial: Draft;
  onSaved: () => void;
}) {
  const [items, setItems] = useState<Draft>(initial);
  const mutation = useMutation((value: Draft) => setNotificationSubscriptions(value));
  const { notify } = useToast();

  const update = (channel: string, patch: Partial<NotificationSubscription>) => {
    setItems((current) =>
      current.map((item) => (item.channel === channel ? { ...item, ...patch } : item)),
    );
  };

  return (
    <div className="stack-sm">
      <div className="table-scroll">
        <table>
          <caption>Personal notification channel subscriptions</caption>
          <thead>
            <tr>
              <th scope="col">Channel</th>
              <th scope="col">Enabled</th>
              <th scope="col">Minimum severity</th>
            </tr>
          </thead>
          <tbody>
            {CHANNELS.map((channel) => {
              const item = items.find((candidate) => candidate.channel === channel) ?? {
                channel,
                enabled: false,
                minimumSeverity: "info",
              };
              return (
                <tr key={channel}>
                  <th scope="row">{humanizeToken(channel)}</th>
                  <td>
                    <label className="checkline" style={{ marginBottom: 0 }}>
                      <input
                        type="checkbox"
                        checked={item.enabled}
                        onChange={(event) =>
                          update(channel, { enabled: event.target.checked })
                        }
                        aria-label={`Enable ${humanizeToken(channel)} notifications`}
                      />
                      {item.enabled ? "Enabled" : "Disabled"}
                    </label>
                  </td>
                  <td>
                    <select
                      aria-label={`Minimum severity for ${humanizeToken(channel)}`}
                      value={item.minimumSeverity}
                      onChange={(event) =>
                        update(channel, {
                          minimumSeverity: event.target
                            .value as NotificationSubscription["minimumSeverity"],
                        })
                      }
                      style={{
                        minHeight: 34,
                        border: "1px solid var(--border-control)",
                        borderRadius: 6,
                        padding: "4px 8px",
                        background: "var(--surface)",
                        color: "var(--text)",
                      }}
                    >
                      {SEVERITIES.map((severity) => (
                        <option key={severity} value={severity}>
                          {humanizeToken(severity)}
                        </option>
                      ))}
                    </select>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
      {mutation.error ? (
        <MutationError error={mutation.error} onReRead={onSaved} />
      ) : null}
      <div className="button-row">
        <Button
          variant="primary"
          icon={<IconCheck size={15} />}
          pending={mutation.pending}
          onClick={async () => {
            const result = await mutation.run(items);
            if (result) {
              notify({ tone: "success", title: "Notification preferences saved" });
              onSaved();
            }
          }}
        >
          Save preferences
        </Button>
        <Button onClick={() => setItems(initial)}>Reset draft</Button>
      </div>
      <p className="form-note">
        Only channel, minimum severity and enabled are persisted. Telegram credentials
        and provider-specific secrets are never edited here.
      </p>
    </div>
  );
}

function InboxRow({ item, onRead }: { item: InboxNotification; onRead: () => void }) {
  const read = item.readAtMillis !== null;
  return (
    <div className="listrow">
      <span style={{ marginTop: 2 }}>
        <StatusPill
          tone={severityTone(item.severity)}
          label={humanizeToken(item.severity)}
        />
      </span>
      <div className="grow">
        <strong>{humanizeToken(item.eventKind)}</strong>
        <p>{item.summary}</p>
        <p className="tiny subtle">
          {formatDateTime(item.createdAtMillis)}
          {item.occurrences > 1 ? ` · ${item.occurrences} occurrences` : ""}
          {item.readAtMillis
            ? ` · Read ${formatDateTime(item.readAtMillis)}`
            : " · Unread"}
        </p>
      </div>
      <div className="tail">
        {read ? (
          <span className="status neutral">Read</span>
        ) : (
          <Button compact onClick={onRead}>
            Mark read
          </Button>
        )}
      </div>
    </div>
  );
}

export function NotificationPreferencesPage() {
  usePageTitle("Notifications");
  const [searchParams, setSearchParams] = useSearchParams();
  const [unreadOnly, setUnreadOnly] = useState(false);
  const subscriptions = useApiResource(
    (signal) => getNotificationSubscriptions(signal),
    "notification-subscriptions",
  );
  const inbox = useApiResource(
    (signal) => listInbox(25, unreadOnly, signal),
    `notification-inbox:${unreadOnly}`,
  );
  const markOne = useMutation((id: string) => markNotificationRead(id));
  const markAll = useMutation(() => markAllNotificationsRead());
  const { notify } = useToast();
  const unread =
    inbox.data?.items.filter((item) => item.readAtMillis === null).length ?? 0;

  const tab =
    searchParams.get("tab") === "preferences" ? "preferences" : "notifications";
  const changeTab = (value: string | null) => {
    const next = new URLSearchParams(searchParams);
    if (value === "preferences") next.set("tab", "preferences");
    else next.delete("tab");
    setSearchParams(next, { replace: true });
  };

  return (
    <>
      <PageHeader
        title="Notifications"
        description="Review notification information and choose how this account wants to be notified."
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={() => {
                subscriptions.reload();
                inbox.reload();
              }}
              pending={inbox.refreshing}
            >
              Refresh
            </Button>
            <LinkButton to="/system/notifications">Delivery monitoring</LinkButton>
          </>
        }
      />
      <Tabs value={tab} onChange={changeTab} keepMounted={false}>
        <Tabs.List aria-label="Notification settings">
          <Tabs.Tab value="notifications">Notifications</Tabs.Tab>
          <Tabs.Tab value="preferences">Notification Preferences</Tabs.Tab>
        </Tabs.List>

        <Tabs.Panel value="notifications" pt="md">
          <Notice
            tone="info"
            icon={<IconInfoCircle size={16} />}
            title="Personal notification information"
          >
            This is the signed-in account&rsquo;s notification record. In-app items can
            be marked read here; delivery attempts and configured channels are shown
            separately so a read item is never mistaken for a successful delivery.
          </Notice>
          <div className="split">
            <div className="stack">
              <Panel
                title="Recent notifications"
                icon={<IconBell size={17} />}
                flush
                actions={
                  <span className="button-row">
                    <label className="checkline" style={{ marginBottom: 0 }}>
                      <input
                        type="checkbox"
                        checked={unreadOnly}
                        onChange={(event) => setUnreadOnly(event.target.checked)}
                      />
                      Unread only
                    </label>
                    <Button
                      compact
                      pending={markAll.pending}
                      disabled={unread === 0}
                      onClick={async () => {
                        const result = await markAll.run();
                        if (result) {
                          notify({
                            tone: "success",
                            title: `${result.updated} notification(s) marked read`,
                          });
                          inbox.reload();
                        }
                      }}
                    >
                      Mark all read
                    </Button>
                  </span>
                }
              >
                <AsyncBoundary
                  status={inbox.status}
                  error={inbox.error}
                  data={inbox.data}
                  onRetry={inbox.reload}
                  isEmpty={
                    (inbox.data?.items.length ?? 0) === 0 && inbox.status === "ready"
                  }
                  emptyTitle="Inbox is empty"
                  emptyBody={
                    unreadOnly
                      ? "No unread in-app notifications."
                      : "No in-app notifications were returned."
                  }
                  stale={inbox.stale}
                  updatedAt={inbox.updatedAt}
                >
                  <div className="stack-sm">
                    {(inbox.data?.items ?? []).map((item) => (
                      <InboxRow
                        key={item.id}
                        item={item}
                        onRead={async () => {
                          const result = await markOne.run(item.id);
                          if (result !== null) {
                            notify({
                              tone: "success",
                              title: "Notification marked read",
                            });
                            inbox.reload();
                          }
                        }}
                      />
                    ))}
                    {markOne.error ? (
                      <MutationError error={markOne.error} onReRead={inbox.reload} />
                    ) : null}
                    {markAll.error ? (
                      <MutationError error={markAll.error} onReRead={inbox.reload} />
                    ) : null}
                  </div>
                </AsyncBoundary>
              </Panel>
            </div>
            <div className="stack">
              <Panel title="Notification information">
                <KeyValueList
                  items={[
                    { term: "Unread", value: unread },
                    { term: "Returned", value: inbox.data?.items.length ?? 0 },
                    { term: "Limit", value: 25 },
                    { term: "Filter", value: unreadOnly ? "Unread only" : "All" },
                  ]}
                />
                <p className="muted-block">
                  Channel subscriptions and minimum severity are configured in the
                  Notification Preferences tab. Admin delivery monitoring records
                  attempts for diagnostic purposes and is separate from this account
                  inbox.
                </p>
              </Panel>
            </div>
          </div>
        </Tabs.Panel>

        <Tabs.Panel value="preferences" pt="md">
          <Notice tone="info" icon={<IconBell size={16} />} title="Personal scope">
            These settings belong to the signed-in account. Preferences change how this
            account receives notifications; they do not change the content of the
            notifications themselves. Telegram credential configuration is not edited
            here.
          </Notice>
          <Panel title="Channel subscriptions" icon={<IconBell size={17} />}>
            <AsyncBoundary
              status={subscriptions.status}
              error={subscriptions.error}
              data={subscriptions.data}
              onRetry={subscriptions.reload}
              forbiddenCapability="authenticated session"
              stale={subscriptions.stale}
              updatedAt={subscriptions.updatedAt}
            >
              {subscriptions.data ? (
                <SubscriptionForm
                  key={JSON.stringify(subscriptions.data.items)}
                  initial={subscriptions.data.items}
                  onSaved={subscriptions.reload}
                />
              ) : null}
            </AsyncBoundary>
          </Panel>
        </Tabs.Panel>
      </Tabs>
    </>
  );
}
