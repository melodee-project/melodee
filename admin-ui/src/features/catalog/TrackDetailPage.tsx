import { useState } from "react";
import { useParams } from "react-router";
import { MultiSelect, Select, TextInput } from "@mantine/core";
import {
  IconAlertTriangle,
  IconCheck,
  IconDisc,
  IconExternalLink,
  IconLock,
  IconMusic,
  IconRefresh,
  IconUser,
} from "@tabler/icons-react";
import {
  getTrack,
  getTrackLocks,
  getTrackQuality,
  listGenres,
  listStorageAssets,
  replaceTrackCredits,
  setPreferredAsset,
  setTrackGenres,
  updateTrack,
} from "../../api/endpoints";
import type { StorageAsset, TrackCredit, TrackDetail } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import {
  PageHeader,
  Panel,
  StatusPill,
  KeyValueList,
  Notice,
  SectionHeader,
} from "../../design-system/layout";
import {
  AsyncBoundary,
  EmptyState,
  ForbiddenState,
  MutationError,
} from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button, LinkButton } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import { formatBytes, formatDuration, humanizeToken } from "../../shared/format";
import { assetStatus } from "../../shared/status";

const ASSET_COLUMNS: ReadonlyArray<Column<StorageAsset>> = [
  {
    key: "format",
    header: "Format",
    render: (asset) => humanizeToken(asset.mediaFormat),
  },
  {
    key: "bytes",
    header: "Bytes",
    numeric: true,
    render: (asset) => formatBytes(asset.byteSize),
  },
  {
    key: "duration",
    header: "Duration",
    numeric: true,
    render: (asset) => formatDuration(asset.durationMs),
  },
  {
    key: "state",
    header: "State",
    render: (asset) => {
      const status = assetStatus(asset.lifecycleState);
      return (
        <StatusPill tone={status.tone} label={status.label} tooltip={status.tooltip} />
      );
    },
  },
  {
    key: "flags",
    header: "Flags",
    render: (asset) => (
      <span className="button-row" style={{ gap: 4 }}>
        {asset.preferred ? <span className="status primary">Preferred</span> : null}
        {asset.quarantined ? <span className="status danger">Quarantined</span> : null}
        {asset.locked ? <span className="status neutral">Locked</span> : null}
        {!asset.available ? <span className="status danger">Unavailable</span> : null}
      </span>
    ),
  },
  {
    key: "path",
    header: "Relative path",
    render: (asset) => <span className="mono">{asset.relativePath ?? "—"}</span>,
  },
];

function GenresEditor({
  trackId,
  initial,
  disabledReason,
  onSaved,
}: {
  trackId: string;
  initial: string[];
  disabledReason?: string;
  onSaved: () => void;
}) {
  const [selected, setSelected] = useState<string[]>(initial);
  const genres = useApiResource((signal) => listGenres(signal), "genre-registry");
  const mutation = useMutation((values: string[]) => setTrackGenres(trackId, values));
  const { notify } = useToast();

  return (
    <div className="stack-sm">
      {disabledReason ? (
        <Notice
          tone="warning"
          icon={<IconLock size={16} />}
          title="Editing is not available"
        >
          {disabledReason}
        </Notice>
      ) : null}
      <MultiSelect
        label="Canonical genres"
        description="Genres come from the installation’s controlled vocabulary; free text is not invented."
        data={genres.data?.items.map((genre) => genre.name) ?? []}
        value={selected}
        onChange={setSelected}
        searchable
        clearable
        disabled={Boolean(disabledReason) || genres.status === "forbidden"}
        nothingFoundMessage="No canonical genre matched"
        maxDropdownHeight={260}
      />
      {genres.status === "forbidden" ? (
        <Notice tone="warning" title="Genre registry unavailable">
          The server denied the genre registry read. Existing genres remain displayed;
          saving is disabled because unsupported values cannot be validated.
        </Notice>
      ) : null}
      {mutation.error ? (
        <MutationError error={mutation.error} onReRead={onSaved} />
      ) : null}
      <div className="button-row">
        <Button
          variant="primary"
          icon={<IconCheck size={15} />}
          pending={mutation.pending}
          disabled={Boolean(disabledReason) || genres.status !== "ready"}
          onClick={async () => {
            const result = await mutation.run(selected);
            if (result) {
              notify({
                tone: "success",
                title: "Genres saved",
                message: "The server returned the saved values.",
              });
              onSaved();
            }
          }}
        >
          Save genres
        </Button>
        <Button
          onClick={() => setSelected(initial)}
          disabled={Boolean(disabledReason) || mutation.pending}
        >
          Reset draft
        </Button>
        <span className="form-note">
          Sends the exact registry values; no server-side ranking is inferred.
        </span>
      </div>
    </div>
  );
}

function TrackTitleEditor({
  track,
  disabledReason,
  onSaved,
}: {
  track: TrackDetail;
  disabledReason?: string;
  onSaved: () => void;
}) {
  const [title, setTitle] = useState(track.title);
  const mutation = useMutation((value: string) =>
    updateTrack(track.id, { revision: track.revision ?? 0, title: value }),
  );
  const { notify } = useToast();
  return (
    <div className="stack-sm">
      {disabledReason ? (
        <Notice tone="warning" title="Editing is not available">
          {disabledReason}
        </Notice>
      ) : null}
      <div className="field">
        <label htmlFor="track-edit-title">
          Canonical title <span className="field-required">*</span>
        </label>
        <TextInput
          id="track-edit-title"
          value={title}
          maxLength={1000}
          onChange={(event) => setTitle(event.currentTarget.value)}
          disabled={Boolean(disabledReason) || mutation.pending}
        />
      </div>
      {mutation.error ? (
        <MutationError error={mutation.error} onReRead={onSaved} />
      ) : null}
      <div className="button-row">
        <Button
          variant="primary"
          icon={<IconCheck size={15} />}
          pending={mutation.pending}
          disabled={Boolean(disabledReason) || title.trim().length === 0}
          onClick={async () => {
            const result = await mutation.run(title.trim());
            if (result) {
              notify({
                tone: "success",
                title: "Track corrected",
                message: `Server revision ${result.revision}.`,
              });
              onSaved();
            }
          }}
        >
          Save title
        </Button>
        <Button onClick={() => setTitle(track.title)} disabled={mutation.pending}>
          Reset draft
        </Button>
        <span className="form-note">
          Conditional on revision {track.revision}. A conflict is shown with a re-read
          action instead of overwriting the newer edit.
        </span>
      </div>
    </div>
  );
}

type CreditDraft = {
  artistId: string;
  role: string;
  position: string;
  billingText: string;
};

function CreditsEditor({
  track,
  credits,
  disabledReason,
  onSaved,
}: {
  track: TrackDetail;
  credits: TrackCredit[];
  disabledReason?: string;
  onSaved: () => void;
}) {
  const [rows, setRows] = useState<CreditDraft[]>(
    credits.map((credit) => ({
      artistId: credit.artistId,
      role: credit.role,
      position: String(credit.position),
      billingText: credit.billingText ?? "",
    })),
  );
  const mutation = useMutation((input: CreditDraft[]) =>
    replaceTrackCredits(track.id, {
      revision: track.revision ?? 0,
      credits: input.map((row) => ({
        artistId: row.artistId.trim(),
        role: row.role,
        position: Number(row.position),
        billingText: row.billingText.trim() ? row.billingText.trim() : null,
      })),
    }),
  );
  const { notify } = useToast();
  return (
    <div className="stack-sm">
      {disabledReason ? (
        <Notice tone="warning" title="Credit editing is not available">
          {disabledReason}
        </Notice>
      ) : null}
      {rows.length === 0 ? (
        <p className="muted-block">No structured credits are currently recorded.</p>
      ) : null}
      {rows.map((row, index) => (
        <div className="form-grid" key={`${index}:${row.artistId}`}>
          <div className="field">
            <label htmlFor={`credit-artist-${index}`}>Artist id</label>
            <TextInput
              id={`credit-artist-${index}`}
              value={row.artistId}
              onChange={(event) => {
                const next = [...rows];
                next[index] = { ...row, artistId: event.currentTarget.value };
                setRows(next);
              }}
              disabled={Boolean(disabledReason) || mutation.pending}
            />
          </div>
          <div className="field">
            <label htmlFor={`credit-role-${index}`}>Role</label>
            <Select
              id={`credit-role-${index}`}
              data={[
                "primary_artist",
                "featured_artist",
                "composer",
                "lyricist",
                "arranger",
                "conductor",
                "orchestra",
                "ensemble",
                "soloist",
                "narrator",
                "producer",
                "remixer",
                "other",
              ]}
              value={row.role}
              onChange={(value) => {
                const next = [...rows];
                next[index] = { ...row, role: value ?? row.role };
                setRows(next);
              }}
              allowDeselect={false}
              disabled={Boolean(disabledReason) || mutation.pending}
            />
          </div>
          <div className="field">
            <label htmlFor={`credit-position-${index}`}>Position</label>
            <TextInput
              id={`credit-position-${index}`}
              value={row.position}
              inputMode="numeric"
              onChange={(event) => {
                const next = [...rows];
                next[index] = { ...row, position: event.currentTarget.value };
                setRows(next);
              }}
              disabled={Boolean(disabledReason) || mutation.pending}
            />
          </div>
          <div className="field">
            <label htmlFor={`credit-billing-${index}`}>Billing text</label>
            <TextInput
              id={`credit-billing-${index}`}
              value={row.billingText}
              onChange={(event) => {
                const next = [...rows];
                next[index] = { ...row, billingText: event.currentTarget.value };
                setRows(next);
              }}
              disabled={Boolean(disabledReason) || mutation.pending}
            />
          </div>
          <div className="button-row" style={{ alignSelf: "end" }}>
            <Button
              variant="danger"
              disabled={Boolean(disabledReason) || mutation.pending}
              onClick={() => setRows(rows.filter((_, cursor) => cursor !== index))}
            >
              Remove
            </Button>
          </div>
        </div>
      ))}
      {mutation.error ? (
        <MutationError error={mutation.error} onReRead={onSaved} />
      ) : null}
      <div className="button-row">
        <Button
          onClick={() =>
            setRows([
              ...rows,
              {
                artistId: "",
                role: "featured_artist",
                position: String(rows.length + 1),
                billingText: "",
              },
            ])
          }
          disabled={Boolean(disabledReason) || mutation.pending}
        >
          Add credit
        </Button>
        <Button
          variant="primary"
          icon={<IconCheck size={15} />}
          pending={mutation.pending}
          disabled={Boolean(disabledReason) || rows.some((row) => !row.artistId.trim())}
          onClick={async () => {
            const result = await mutation.run(rows);
            if (result) {
              notify({
                tone: "success",
                title: "Credits saved",
                message: `Server revision ${result.revision}.`,
              });
              onSaved();
            }
          }}
        >
          Save credits
        </Button>
        <span className="form-note">
          Replaces the complete structured credit set under revision {track.revision}.
          An active credits lock rejects a changed set.
        </span>
      </div>
    </div>
  );
}

function TrackDetailView({ trackId }: { trackId: string }) {
  const { notify } = useToast();
  const capabilities = useCapabilities();
  const catalogDenied = capabilities.check("admin_catalog") === "denied";
  const storageDenied = capabilities.check("admin_storage") === "denied";

  const track = useApiResource(
    (signal) => getTrack(trackId, signal),
    `track:${trackId}`,
  );
  const assets = useApiResource(
    (signal) => listStorageAssets(50, null, { track: trackId }, signal),
    `track-assets:${trackId}`,
  );
  const locks = useApiResource(
    (signal) => getTrackLocks(trackId, signal),
    `track-locks:${trackId}`,
  );
  const quality = useApiResource(
    (signal) => getTrackQuality(trackId, signal),
    `track-quality:${trackId}`,
  );
  const [preferredAsset, setPreferred] = useState<string | null>(null);
  const preferredMutation = useMutation((assetId: string) =>
    setPreferredAsset(trackId, assetId),
  );

  const preferredAssetDetail = track.data?.preferredAsset ?? null;

  return (
    <>
      <PageHeader
        title={track.data?.title ?? "Track"}
        eyebrow="Canonical Track"
        description={<span className="mono">{trackId}</span>}
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={track.reload}
              pending={track.refreshing}
            >
              Refresh
            </Button>
            <LinkButton
              to={`/library/tracks/${trackId}/quality`}
              icon={<IconDisc size={15} />}
            >
              Quality
            </LinkButton>
            <LinkButton
              to={`/corrections/locks/track/${trackId}`}
              icon={<IconLock size={15} />}
            >
              Locks
            </LinkButton>
            <LinkButton to={`/corrections/merge?source=${trackId}`}>Merge</LinkButton>
          </>
        }
      />

      <AsyncBoundary
        status={track.status}
        error={track.error}
        data={track.data}
        onRetry={track.reload}
        forbiddenCapability="catalog read"
        stale={track.stale}
        updatedAt={track.updatedAt}
      >
        {track.data ? (
          <div className="split">
            <div className="stack">
              <Panel title="Identity & metadata" icon={<IconMusic size={17} />}>
                <KeyValueList
                  items={[
                    { term: "Title", value: <strong>{track.data.title}</strong> },
                    {
                      term: "Canonical Track id",
                      value: <span className="mono-block">{track.data.id}</span>,
                    },
                    { term: "Duration", value: formatDuration(track.data.durationMs) },
                    {
                      term: "Favorite",
                      value: track.data.favorite ? (
                        <StatusPill tone="primary" label="Favorite" />
                      ) : (
                        "Not a favorite"
                      ),
                    },
                    {
                      term: "Genres",
                      value:
                        track.data.genres.length > 0
                          ? track.data.genres.join(", ")
                          : "None returned",
                    },
                    {
                      term: "Preferred media",
                      value: preferredAssetDetail ? (
                        <span>
                          {humanizeToken(preferredAssetDetail.format)} ·{" "}
                          {preferredAssetDetail.playable ? "Playable" : "Not playable"}
                        </span>
                      ) : (
                        "No preferred asset returned"
                      ),
                    },
                  ]}
                />
                <p className="muted-block" style={{ marginTop: 10 }}>
                  Favorites, memberships and listening history follow this canonical
                  identity. This application offers no generic metadata PATCH, Track
                  delete or playback.
                </p>
              </Panel>

              <Panel title="Correct canonical title" icon={<IconCheck size={17} />}>
                <TrackTitleEditor
                  key={`${track.data.revision}:${track.data.title}`}
                  track={track.data}
                  disabledReason={
                    catalogDenied
                      ? "The server reports that this account lacks admin_catalog."
                      : undefined
                  }
                  onSaved={track.reload}
                />
              </Panel>

              <Panel title="Structured credits" icon={<IconUser size={17} />}>
                <CreditsEditor
                  key={`${track.data.revision}:credits`}
                  track={track.data}
                  credits={track.data.credits ?? []}
                  disabledReason={
                    catalogDenied
                      ? "The server reports that this account lacks admin_catalog."
                      : undefined
                  }
                  onSaved={track.reload}
                />
              </Panel>

              <Panel title="Release memberships" icon={<IconDisc size={17} />} flush>
                <DataTable
                  rows={track.data.memberships ?? []}
                  columns={[
                    {
                      key: "release",
                      header: "Release",
                      render: (membership) => (
                        <LinkButton
                          to={`/library/releases/${membership.releaseId}`}
                          variant="ghost"
                        >
                          {membership.releaseTitle}
                        </LinkButton>
                      ),
                    },
                    {
                      key: "position",
                      header: "Disc · position",
                      render: (membership) =>
                        `${membership.discNumber} · ${membership.position}`,
                    },
                    {
                      key: "addition",
                      header: "Addition",
                      render: (membership) => (membership.isAddition ? "Yes" : "No"),
                    },
                  ]}
                  rowKey={(membership) => membership.id}
                  caption="Release memberships for this canonical Track"
                  minWidth={560}
                  empty={<EmptyState title="No Release membership" />}
                />
                {track.data.membershipsTruncated ? (
                  <p className="form-note" style={{ padding: 12 }}>
                    Showing {(track.data.memberships ?? []).length} of{" "}
                    {track.data.membershipTotal ?? 0} memberships. The list is bounded
                    by the API.
                  </p>
                ) : null}
              </Panel>

              <Panel title="Genres" icon={<IconMusic size={17} />}>
                <GenresEditor
                  key={track.data.genres.join("|")}
                  trackId={trackId}
                  initial={track.data.genres}
                  disabledReason={
                    catalogDenied
                      ? "The server reports that this account lacks admin_catalog. Saving is disabled; the server remains authoritative."
                      : undefined
                  }
                  onSaved={track.reload}
                />
              </Panel>

              <Panel
                title="Storage assets for this Track"
                icon={<IconDisc size={17} />}
                actions={
                  <LinkButton to={`/storage/assets?track=${trackId}`}>
                    Open in Assets
                  </LinkButton>
                }
                flush
              >
                {storageDenied ? (
                  <div className="panel-body">
                    <ForbiddenState capability="admin_storage" retry={assets.reload} />
                  </div>
                ) : (
                  <AsyncBoundary
                    status={assets.status}
                    error={assets.error}
                    data={assets.data}
                    onRetry={assets.reload}
                    isEmpty={assets.data?.items.length === 0}
                    emptyTitle="No storage assets"
                    emptyBody="The asset inventory returned no physical media for this Track."
                    forbiddenCapability="admin_storage"
                    stale={assets.stale}
                    updatedAt={assets.updatedAt}
                  >
                    <DataTable
                      rows={assets.data?.items ?? []}
                      columns={ASSET_COLUMNS}
                      rowKey={(asset) => asset.id}
                      caption="Physical media assets for the selected Track"
                      minWidth={860}
                      empty={<EmptyState title="No storage assets" />}
                    />
                  </AsyncBoundary>
                )}
                <div
                  className="panel-body"
                  style={{ borderTop: "1px solid var(--border)" }}
                >
                  <SectionHeader
                    title="Explicit preferred media"
                    hint="Editorial acceptance only; the server never auto-upgrades preferred media."
                  />
                  {assets.data && assets.data.items.length > 0 ? (
                    <div className="stack-sm">
                      <Select
                        label="Asset"
                        placeholder="Select an available asset"
                        data={assets.data.items
                          .filter((asset) => asset.available)
                          .map((asset) => ({
                            value: asset.id,
                            label: `${asset.mediaFormat} · ${formatBytes(asset.byteSize)} · ${asset.id.slice(0, 8)}`,
                          }))}
                        value={preferredAsset}
                        onChange={setPreferred}
                        disabled={catalogDenied || preferredMutation.pending}
                        nothingFoundMessage="No available asset"
                      />
                      <div className="button-row">
                        <Button
                          variant="primary"
                          disabled={
                            !preferredAsset ||
                            catalogDenied ||
                            preferredAsset === preferredAssetDetail?.id
                          }
                          onClick={() => setPreferred(preferredAsset)}
                        >
                          Review preferred-media change
                        </Button>
                      </div>
                      {catalogDenied ? (
                        <Notice tone="warning" title="Preferred media is read-only">
                          The account lacks the admin_catalog capability reported by the
                          server.
                        </Notice>
                      ) : null}
                    </div>
                  ) : (
                    <p className="muted-block">
                      No selectable asset was returned for this Track.
                    </p>
                  )}
                </div>
              </Panel>
            </div>

            <div className="stack">
              <Panel title="Editorial actions" icon={<IconExternalLink size={17} />}>
                <div className="stack-sm">
                  <LinkButton to={`/library/tracks/${trackId}/quality`}>
                    Quality assessment
                  </LinkButton>
                  <LinkButton to={`/corrections/locks/track/${trackId}`}>
                    Metadata & asset locks
                  </LinkButton>
                  <LinkButton to={`/corrections/merge?source=${trackId}`}>
                    Merge this Track into another
                  </LinkButton>
                  <LinkButton to={`/library/artwork/track/${trackId}`}>
                    Artwork management
                  </LinkButton>
                </div>
              </Panel>

              <Panel title="Quality coverage" icon={<IconAlertTriangle size={17} />}>
                {catalogDenied ? (
                  <ForbiddenState capability="admin_catalog" retry={quality.reload} />
                ) : (
                  <AsyncBoundary
                    status={quality.status}
                    error={quality.error}
                    data={quality.data}
                    onRetry={quality.reload}
                    forbiddenCapability="admin_catalog"
                  >
                    {quality.data ? (
                      <KeyValueList
                        items={[
                          { term: "Coverage", value: quality.data.coverage },
                          {
                            term: "Metadata score",
                            value: quality.data.metadataScore ?? "—",
                          },
                          {
                            term: "Audio score",
                            value: quality.data.audioScore ?? "—",
                          },
                          {
                            term: "Combined",
                            value: quality.data.combinedScore ?? "—",
                          },
                          {
                            term: "Eligible",
                            value:
                              quality.data.eligible === null
                                ? "Unknown"
                                : quality.data.eligible
                                  ? "Eligible"
                                  : "Not eligible",
                          },
                        ]}
                      />
                    ) : null}
                  </AsyncBoundary>
                )}
              </Panel>

              <Panel
                title="Active locks"
                icon={<IconLock size={17} />}
                actions={
                  <LinkButton to={`/corrections/locks/track/${trackId}`}>
                    Manage
                  </LinkButton>
                }
              >
                {catalogDenied ? (
                  <ForbiddenState capability="admin_catalog" retry={locks.reload} />
                ) : (
                  <AsyncBoundary
                    status={locks.status}
                    error={locks.error}
                    data={locks.data}
                    onRetry={locks.reload}
                    forbiddenCapability="admin_catalog"
                  >
                    {locks.data ? (
                      locks.data.fields.length === 0 && !locks.data.assetLocked ? (
                        <p className="muted-block">
                          No active field or asset lock was returned.
                        </p>
                      ) : (
                        <KeyValueList
                          items={[
                            ...locks.data.fields.map((lock) => ({
                              term: humanizeToken(lock.field),
                              value: `${lock.value} — ${lock.reason}`,
                            })),
                            {
                              term: "Asset lock",
                              value: locks.data.assetLocked ? "Active" : "Not active",
                            },
                          ]}
                        />
                      )
                    ) : null}
                  </AsyncBoundary>
                )}
              </Panel>

              <p className="subtle tiny">
                Canonical identity is preserved across Release memberships. This page
                never merges recordings by title and never fabricates metadata.
              </p>
            </div>
          </div>
        ) : null}
      </AsyncBoundary>

      <ConfirmDialog
        opened={preferredAsset !== null && preferredAsset !== preferredAssetDetail?.id}
        title="Accept preferred media asset"
        intro="This changes which physical media asset is presented as the Track's preferred media. The server records the editorial acceptance."
        entity={{
          label: "Track",
          value: track.data?.title ?? trackId,
          detail: preferredAsset ? `Target asset ${preferredAsset}` : undefined,
        }}
        consequence="Existing media is not deleted. Availability and playability are reported by the server after the change."
        confirmLabel="Accept preferred asset"
        pending={preferredMutation.pending}
        error={preferredMutation.error}
        onCancel={() => {
          setPreferred(null);
          preferredMutation.reset();
        }}
        onConfirm={async () => {
          if (!preferredAsset) return;
          const result = await preferredMutation.run(preferredAsset);
          if (result !== null) {
            notify({ tone: "success", title: "Preferred asset updated" });
            setPreferred(null);
            track.reload();
            assets.reload();
          }
        }}
        onResolveConflict={() => {
          track.reload();
          assets.reload();
        }}
      />
    </>
  );
}

export function TrackDetailPage() {
  const { trackId = "" } = useParams();
  usePageTitle("Track detail");
  return trackId ? <TrackDetailView trackId={trackId} /> : null;
}
