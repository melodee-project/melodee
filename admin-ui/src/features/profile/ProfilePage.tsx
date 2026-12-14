import { useEffect, useState } from "react";
import { useParams } from "react-router";
import {
  IconActivity,
  IconClock,
  IconDevices,
  IconHeart,
  IconRefresh,
  IconStar,
  IconThumbDown,
  IconUser,
} from "@tabler/icons-react";
import {
  getAdminAccountAvatar,
  getAdminAccountProfile,
  getOwnAvatar,
  getOwnProfile,
} from "../../api/endpoints";
import { ApiError } from "../../api/errors";
import { avatarInitials } from "../../shared/avatar";
import { toInlineImage } from "../../shared/inlineImage";
import type {
  Profile,
  ProfileActivity,
  ProfileArtist,
  ProfileCredential,
  ProfileNowPlaying,
  ProfileRelease,
  ProfileSession,
  ProfileTrack,
} from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import {
  formatCount,
  formatDateTime,
  formatDuration,
  humanizeToken,
  shortId,
} from "../../shared/format";
import {
  PageHeader,
  Panel,
  KeyValueList,
  Notice,
  StatusPill,
} from "../../design-system/layout";
import { MetricGrid } from "../../design-system/MetricGrid";
import { BarChart } from "../../design-system/Charts";
import { DataTable, type Column } from "../../design-system/DataTable";
import { AsyncBoundary, EmptyState } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";

type ListenerStateRow = {
  entity: string;
  favorites: number;
  ratings: number;
  dislikes: number;
  pins: number;
};

const LISTENER_COLUMNS: ReadonlyArray<Column<ListenerStateRow>> = [
  { key: "entity", header: "Entity", render: (row) => row.entity },
  {
    key: "favorites",
    header: "Favorites",
    numeric: true,
    render: (row) => formatCount(row.favorites),
  },
  {
    key: "ratings",
    header: "Ratings",
    numeric: true,
    render: (row) => formatCount(row.ratings),
  },
  {
    key: "dislikes",
    header: "Dislikes",
    numeric: true,
    render: (row) => formatCount(row.dislikes),
  },
  {
    key: "pins",
    header: "Pins",
    numeric: true,
    render: (row) => formatCount(row.pins),
  },
];

const ACTIVITY_COLUMNS: ReadonlyArray<Column<ProfileActivity>> = [
  {
    key: "when",
    header: "When",
    render: (row) => formatDateTime(row.occurredAtMillis),
  },
  {
    key: "track",
    header: "Track",
    render: (row) => (
      <span className="id-cell">
        {row.title}
        <span className="row-sub mono">{shortId(row.trackId)}</span>
      </span>
    ),
  },
  { key: "source", header: "Source", render: (row) => humanizeToken(row.source) },
  {
    key: "played",
    header: "Played",
    numeric: true,
    render: (row) => formatDuration(row.playedMillis),
  },
];

const SESSION_COLUMNS: ReadonlyArray<Column<ProfileSession>> = [
  {
    key: "session",
    header: "Session",
    render: (row) => (
      <span className="id-cell">
        {shortId(row.id)}
        <span className="row-sub">family {shortId(row.familyId)}</span>
      </span>
    ),
  },
  { key: "method", header: "Method", render: (row) => humanizeToken(row.method) },
  {
    key: "issued",
    header: "Issued",
    render: (row) => formatDateTime(row.issuedAtMillis),
  },
  {
    key: "rotate",
    header: "Refresh by",
    render: (row) => formatDateTime(row.rotateAtMillis),
  },
  {
    key: "expiry",
    header: "Expires",
    render: (row) => formatDateTime(row.absoluteExpiryMillis),
  },
  {
    key: "state",
    header: "State",
    render: (row) =>
      row.current ? (
        <StatusPill tone="primary" label="This session" />
      ) : row.accessValid ? (
        <StatusPill tone="success" label="Active" />
      ) : (
        <StatusPill tone="warning" label="Refresh only" />
      ),
  },
];

const CREDENTIAL_COLUMNS: ReadonlyArray<Column<ProfileCredential>> = [
  {
    key: "label",
    header: "Device",
    render: (row) => (
      <span className="id-cell">
        {row.label}
        <span className="row-sub mono">{shortId(row.id)}</span>
      </span>
    ),
  },
  { key: "protocol", header: "Protocol", render: (row) => humanizeToken(row.protocol) },
  {
    key: "created",
    header: "Created",
    render: (row) => formatDateTime(row.createdAtMillis),
  },
  {
    key: "lastUsed",
    header: "Last used",
    render: (row) =>
      row.lastUsedAtMillis === null ? "Never" : formatDateTime(row.lastUsedAtMillis),
  },
  {
    key: "state",
    header: "State",
    render: (row) =>
      row.revoked ? (
        <StatusPill tone="danger" label="Revoked" />
      ) : (
        <StatusPill tone="success" label="Active" />
      ),
  },
];

const NOW_PLAYING_COLUMNS: ReadonlyArray<Column<ProfileNowPlaying>> = [
  {
    key: "track",
    header: "Track",
    render: (row) => (
      <span className="id-cell">
        {row.trackTitle}
        <span className="row-sub">
          {[row.artistName, row.releaseTitle].filter(Boolean).join(" · ") || "—"}
        </span>
      </span>
    ),
  },
  {
    key: "device",
    header: "Device",
    render: (row) => (
      <span className="id-cell">
        {row.deviceLabel ?? "Unlabelled device"}
        <span className="row-sub">
          {row.clientName ? `${row.clientName} · ` : ""}
          {humanizeToken(row.protocol)}
        </span>
      </span>
    ),
  },
  {
    key: "position",
    header: "Position",
    render: (row) =>
      `${formatDuration(row.positionMillis)} / ${formatDuration(row.durationMillis)}`,
  },
  {
    key: "seen",
    header: "Last seen",
    render: (row) => formatDateTime(row.lastSeenAtMillis),
  },
  {
    key: "until",
    header: "Likely until",
    render: (row) => formatDateTime(row.expectedEndAtMillis),
  },
];

const TOP_TRACK_COLUMNS: ReadonlyArray<Column<ProfileTrack>> = [
  { key: "title", header: "Track", render: (row) => row.title },
  {
    key: "plays",
    header: "Plays",
    numeric: true,
    render: (row) => formatCount(row.plays),
  },
  {
    key: "played",
    header: "Played",
    numeric: true,
    render: (row) => formatDuration(row.playedMillis),
  },
];

const TOP_ARTIST_COLUMNS: ReadonlyArray<Column<ProfileArtist>> = [
  { key: "name", header: "Artist", render: (row) => row.name },
  {
    key: "plays",
    header: "Plays",
    numeric: true,
    render: (row) => formatCount(row.plays),
  },
  {
    key: "played",
    header: "Played",
    numeric: true,
    render: (row) => formatDuration(row.playedMillis),
  },
];

const TOP_RELEASE_COLUMNS: ReadonlyArray<Column<ProfileRelease>> = [
  { key: "title", header: "Release", render: (row) => row.title },
  {
    key: "plays",
    header: "Plays",
    numeric: true,
    render: (row) => formatCount(row.plays),
  },
  {
    key: "played",
    header: "Played",
    numeric: true,
    render: (row) => formatDuration(row.playedMillis),
  },
];

function timezone(): string {
  return Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
}

function ProfileContent({ data }: { data: Profile }) {
  const counts = data.counts;
  const favorites =
    counts.favoriteTracks + counts.favoriteArtists + counts.favoriteReleases;
  const dislikes =
    counts.dislikedTracks + counts.dislikedArtists + counts.dislikedReleases;
  const ratings = counts.ratedTracks + counts.ratedArtists + counts.ratedReleases;
  const listenerRows: ListenerStateRow[] = [
    {
      entity: "Tracks",
      favorites: counts.favoriteTracks,
      ratings: counts.ratedTracks,
      dislikes: counts.dislikedTracks,
      pins: counts.pinnedTracks,
    },
    {
      entity: "Artists",
      favorites: counts.favoriteArtists,
      ratings: counts.ratedArtists,
      dislikes: counts.dislikedArtists,
      pins: counts.pinnedArtists,
    },
    {
      entity: "Releases",
      favorites: counts.favoriteReleases,
      ratings: counts.ratedReleases,
      dislikes: counts.dislikedReleases,
      pins: counts.pinnedReleases,
    },
  ];
  const daily = data.stats.days.map((day) => ({
    label: day.date.slice(5),
    value: day.plays,
  }));
  const windowDays = Math.max(
    1,
    Math.round((data.stats.toMillis - data.stats.fromMillis) / 86_400_000),
  );

  return (
    <div className="stack">
      <MetricGrid
        metrics={[
          {
            label: "Plays",
            value: formatCount(counts.qualifiedPlays),
            note: "Qualified plays, all time",
            icon: <IconActivity size={18} />,
            tone: "info",
          },
          {
            label: "Played time",
            value: formatDuration(counts.playedMillis),
            note: "Qualified time, all time",
            icon: <IconClock size={18} />,
          },
          {
            label: "Favorites",
            value: formatCount(favorites),
            note: "Tracks · Artists · Releases",
            icon: <IconHeart size={18} />,
          },
          {
            label: "Dislikes",
            value: formatCount(dislikes),
            note: "Tracks · Artists · Releases",
            icon: <IconThumbDown size={18} />,
          },
          {
            label: "Ratings",
            value: formatCount(ratings),
            note: "Tracks · Artists · Releases",
            icon: <IconStar size={18} />,
          },
          {
            label: "Devices",
            value: formatCount(
              data.devices.sessions.length +
                data.devices.compatibilityCredentials.filter((item) => !item.revoked)
                  .length,
            ),
            note: "Sessions + compatibility credentials",
            icon: <IconDevices size={18} />,
          },
        ]}
      />

      {data.account.isSelf ? (
        <Notice tone="info" title="This is your profile">
          You can see your own account activity and devices here. Platform
          administrators holding <code className="code-inline">admin_accounts</code> can
          see the same profile; contact addresses and credential secrets are never
          shown.
        </Notice>
      ) : (
        <Notice tone="warning" title="Administrator view of another account">
          This profile is visible because your account holds{" "}
          <code className="code-inline">admin_accounts</code>. It shows listening
          activity, counts and device inventory for the target account, but never
          contact addresses, credential secrets or protected authentication objects.
        </Notice>
      )}

      <div className="grid2">
        <Panel title="Account" icon={<IconUser size={17} />}>
          <KeyValueList
            items={[
              {
                term: "Status",
                value:
                  data.account.status === "active" ? (
                    <StatusPill tone="success" label="Active" />
                  ) : (
                    <StatusPill tone="danger" label="Disabled" />
                  ),
              },
              { term: "Created", value: formatDateTime(data.account.createdAtMillis) },
              {
                term: "Account id",
                value: <span className="mono-block">{data.account.id}</span>,
              },
              {
                term: "Capabilities",
                value:
                  data.account.capabilities.length === 0 ? (
                    "None"
                  ) : (
                    <span className="mono">{data.account.capabilities.join(", ")}</span>
                  ),
              },
              {
                term: "Verified contacts",
                value: formatCount(data.account.verifiedContacts),
              },
              { term: "Passkeys", value: formatCount(data.account.passkeys) },
              {
                term: "Active sessions",
                value: formatCount(data.account.activeSessions),
              },
            ]}
          />
        </Panel>
        <Panel title="Listener state" flush>
          <DataTable
            rows={listenerRows}
            columns={LISTENER_COLUMNS}
            rowKey={(row) => row.entity}
            caption="All-time favorites (likes), ratings, dislikes and pins"
            minWidth={520}
          />
        </Panel>
      </div>

      <Panel
        title={`Listening statistics · last ${windowDays} days`}
        sub={`${formatDateTime(data.stats.fromMillis)} – ${formatDateTime(data.stats.toMillis)} · ${data.stats.timezone}`}
      >
        <KeyValueList
          items={[
            { term: "Plays", value: formatCount(data.stats.totals.plays) },
            {
              term: "Played time",
              value: formatDuration(data.stats.totals.playedMillis),
            },
            {
              term: "Distinct Tracks",
              value: formatCount(data.stats.totals.distinctTracks),
            },
            {
              term: "Distinct Artists",
              value: formatCount(data.stats.totals.distinctArtists),
            },
            {
              term: "Distinct Releases",
              value: formatCount(data.stats.totals.distinctReleases),
            },
          ]}
        />
        <BarChart
          data={daily}
          unit="plays"
          ariaLabel="Daily qualified plays in the profile statistics window"
        />
        <div className="grid3">
          <Panel title="Top Tracks" flush>
            <DataTable
              rows={data.stats.topTracks}
              columns={TOP_TRACK_COLUMNS}
              rowKey={(row) => row.trackId}
              caption="Top Tracks in the statistics window"
              minWidth={360}
              empty={<EmptyState title="No Tracks in this window" />}
            />
          </Panel>
          <Panel title="Top Artists" flush>
            <DataTable
              rows={data.stats.topArtists}
              columns={TOP_ARTIST_COLUMNS}
              rowKey={(row) => row.artistId}
              caption="Top Artists in the statistics window"
              minWidth={360}
              empty={<EmptyState title="No Artists in this window" />}
            />
          </Panel>
          <Panel title="Top Releases" flush>
            <DataTable
              rows={data.stats.topReleases}
              columns={TOP_RELEASE_COLUMNS}
              rowKey={(row) => row.releaseId}
              caption="Top Releases in the statistics window"
              minWidth={360}
              empty={<EmptyState title="No Releases in this window" />}
            />
          </Panel>
        </div>
      </Panel>

      <Panel title="Recent activity" flush>
        <DataTable
          rows={data.recentActivity}
          columns={ACTIVITY_COLUMNS}
          rowKey={(row) => row.id}
          caption="Recent qualified plays"
          minWidth={760}
          empty={<EmptyState title="No recent qualified plays" />}
        />
      </Panel>

      <div className="grid2">
        <Panel title="Interactive sessions" flush>
          <DataTable
            rows={data.devices.sessions}
            columns={SESSION_COLUMNS}
            rowKey={(row) => row.id}
            caption="Active interactive session families"
            minWidth={760}
            empty={<EmptyState title="No active sessions" />}
          />
        </Panel>
        <Panel title="Compatibility devices" flush>
          <DataTable
            rows={data.devices.compatibilityCredentials}
            columns={CREDENTIAL_COLUMNS}
            rowKey={(row) => row.id}
            caption="Compatibility credentials, including revoked credentials"
            minWidth={760}
            empty={<EmptyState title="No compatibility credentials" />}
          />
        </Panel>
      </div>

      <Panel title="Now playing" flush>
        <DataTable
          rows={data.nowPlaying}
          columns={NOW_PLAYING_COLUMNS}
          rowKey={(row) => `${row.deviceId}:${row.trackId}`}
          caption="Sessions likely playing for this account"
          minWidth={860}
          empty={<EmptyState title="Nothing is likely playing right now" />}
        />
      </Panel>
    </div>
  );
}

function ProfileAvatar({ profile }: { profile: Profile }) {
  const { account } = profile;
  const key = `${account.id}:${account.isSelf}:${account.avatarRevision ?? "none"}`;
  const [loaded, setLoaded] = useState<{
    key: string;
    src: string | null;
    failed: boolean;
  } | null>(null);

  useEffect(() => {
    if (account.avatarRevision === null) return;
    let cancelled = false;
    const read = account.isSelf ? getOwnAvatar() : getAdminAccountAvatar(account.id);
    read
      .then((blob) => toInlineImage(blob))
      .then((image) => {
        if (!cancelled) setLoaded({ key, src: image, failed: false });
      })
      .catch((error: unknown) => {
        if (cancelled || (error instanceof ApiError && error.kind === "aborted")) {
          return;
        }
        if (!cancelled) setLoaded({ key, src: null, failed: true });
      });
    return () => {
      cancelled = true;
    };
  }, [account.avatarRevision, account.id, account.isSelf, key]);

  const current = loaded?.key === key ? loaded : null;
  const src = current?.src ?? null;

  return (
    <div
      className="profile-avatar"
      style={{
        width: 72,
        height: 72,
        borderRadius: "50%",
        overflow: "hidden",
        border: "1px solid var(--border)",
        background: "var(--primary-soft)",
        color: "var(--primary-text)",
        display: "grid",
        placeItems: "center",
        flex: "0 0 auto",
        fontWeight: 700,
      }}
    >
      {src ? (
        <img
          src={src}
          alt={`Profile image for ${account.displayName}`}
          style={{ width: "100%", height: "100%", objectFit: "cover" }}
        />
      ) : (
        <span aria-hidden="true">{avatarInitials(account.displayName)}</span>
      )}
      {current?.failed ? (
        <span className="visually-hidden">
          The custom profile image could not be loaded.
        </span>
      ) : null}
    </div>
  );
}

export function ProfilePage() {
  const { accountId } = useParams();
  const adminView = Boolean(accountId);
  const profile = useApiResource(
    (signal) =>
      adminView
        ? getAdminAccountProfile(accountId ?? "", timezone(), signal)
        : getOwnProfile(timezone(), signal),
    adminView ? `profile:${accountId}` : "profile:self",
  );
  const data = profile.data;
  usePageTitle(
    data
      ? `${data.account.displayName} · Profile`
      : adminView
        ? "User profile"
        : "My profile",
  );

  return (
    <>
      <PageHeader
        title={data?.account.displayName ?? (adminView ? "User profile" : "My profile")}
        eyebrow={adminView ? "Users & Access" : "My account"}
        description={
          adminView
            ? "Account details, listening activity, statistics and devices for this user."
            : "Your account details, listening activity, statistics and devices."
        }
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={profile.reload}
              pending={profile.refreshing}
            >
              Refresh
            </Button>
            {adminView ? (
              <LinkButton to={`/access/accounts/${accountId}`}>
                Account lifecycle
              </LinkButton>
            ) : (
              <LinkButton to="/settings/appearance">Appearance</LinkButton>
            )}
          </>
        }
      />
      {data ? (
        <div className="row-between" style={{ marginBottom: 16 }}>
          <ProfileAvatar profile={data} />
        </div>
      ) : null}
      <AsyncBoundary
        status={profile.status}
        error={profile.error}
        data={data}
        onRetry={profile.reload}
        forbiddenCapability={adminView ? "admin_accounts" : undefined}
        stale={profile.stale}
        updatedAt={profile.updatedAt}
        loadingLabel="Loading profile"
      >
        {data ? <ProfileContent data={data} /> : null}
      </AsyncBoundary>
    </>
  );
}
