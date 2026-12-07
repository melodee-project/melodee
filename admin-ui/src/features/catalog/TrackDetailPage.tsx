import { useState, type KeyboardEvent } from "react";
import { useNavigate, useParams, useSearchParams } from "react-router";
import { MultiSelect, Select, TextInput } from "@mantine/core";
import {
  IconAlertTriangle,
  IconCheck,
  IconDisc,
  IconExternalLink,
  IconLock,
  IconMusic,
  IconRefresh,
  IconTrash,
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
} from "../../design-system/layout";
import {
  AsyncBoundary,
  EmptyState,
  ForbiddenState,
  MutationError,
} from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { TrackPreview } from "../../design-system/TrackPreview";
import { Button, LinkButton } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import { CatalogDeleteDialog } from "./CatalogDeleteDialog";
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

const TRACK_TABS = [
  { key: "overview", label: "Overview" },
  { key: "curation", label: "Curation" },
  { key: "quality", label: "Quality" },
  { key: "locks", label: "Locks" },
  { key: "assets", label: "Assets" },
] as const;

type TrackTab = (typeof TRACK_TABS)[number]["key"];

function TrackDetailView({ trackId }: { trackId: string }) {
  const { notify } = useToast();
  const navigate = useNavigate();
  const [deleting, setDeleting] = useState(false);
  const capabilities = useCapabilities();
  const catalogDenied = capabilities.check("admin_catalog") === "denied";
  const storageDenied = capabilities.check("admin_storage") === "denied";
  const [searchParams, setSearchParams] = useSearchParams();
  const requestedTab = searchParams.get("tab");
  const tab: TrackTab = TRACK_TABS.some((item) => item.key === requestedTab)
    ? (requestedTab as TrackTab)
    : "overview";

  const setTab = (next: TrackTab) => {
    const params = new URLSearchParams(searchParams);
    if (next === "overview") params.delete("tab");
    else params.set("tab", next);
    setSearchParams(params, { replace: true });
  };

  const onTabKeyDown = (event: KeyboardEvent<HTMLButtonElement>, index: number) => {
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    event.preventDefault();
    const offset = event.key === "ArrowRight" ? 1 : -1;
    const next = (index + offset + TRACK_TABS.length) % TRACK_TABS.length;
    const nextTab = TRACK_TABS[next]!;
    setTab(nextTab.key);
    document.getElementById(`track-tab-${nextTab.key}`)?.focus();
  };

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
  const preferredFormat = preferredAssetDetail?.format;
  const previewable =
    Boolean(preferredAssetDetail?.streamUrl) &&
    preferredAssetDetail?.playable !== false;

  const qualityPanel = (
    <Panel title="Quality assessment" icon={<IconAlertTriangle size={17} />}>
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
                {
                  term: "Coverage",
                  value: (
                    <StatusPill
                      tone={quality.data.coverage === "current" ? "success" : "neutral"}
                      label={humanizeToken(quality.data.coverage)}
                    />
                  ),
                },
                {
                  term: "Metadata",
                  value: quality.data.metadataScore ?? "—",
                },
                { term: "Audio", value: quality.data.audioScore ?? "—" },
                { term: "Combined", value: quality.data.combinedScore ?? "—" },
                {
                  term: "Eligible",
                  value:
                    quality.data.eligible === null
                      ? "Unknown"
                      : quality.data.eligible
                        ? "Eligible"
                        : "Not eligible",
                },
                {
                  term: "Policy revision",
                  value: quality.data.policyRevision ?? "—",
                },
              ]}
            />
          ) : null}
        </AsyncBoundary>
      )}
      <div className="inspector-actions">
        <LinkButton to={`/library/tracks/${trackId}/quality`}>
          Full assessment
        </LinkButton>
      </div>
    </Panel>
  );

  const locksPanel = (
    <Panel
      title="Active locks"
      icon={<IconLock size={17} />}
      actions={
        <LinkButton to={`/corrections/locks/track/${trackId}`}>Manage</LinkButton>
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
              <p className="muted-block">No active field or asset lock was returned.</p>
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
  );

  const assetsTable = (
    <DataTable
      rows={assets.data?.items ?? []}
      columns={ASSET_COLUMNS}
      rowKey={(asset) => asset.id}
      caption="Physical media assets for the selected Track"
      minWidth={860}
      empty={<EmptyState title="No storage assets" />}
    />
  );

  const assetsPanel = (
    <Panel
      title="Media assets"
      icon={<IconDisc size={17} />}
      actions={
        <LinkButton to={`/storage/assets?track=${trackId}`}>Open in Assets</LinkButton>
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
          {assetsTable}
        </AsyncBoundary>
      )}
    </Panel>
  );

  return (
    <>
      <PageHeader
        title={track.data?.title ?? "Track"}
        eyebrow="Canonical Track"
        description={
          <span>
            Inspect canonical identity, Release memberships, preferred media and
            editorial controls. <span className="mono">{trackId}</span>
          </span>
        }
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={() => {
                track.reload();
                assets.reload();
                locks.reload();
                quality.reload();
              }}
              pending={track.refreshing}
            >
              Refresh
            </Button>
            <InputPreviewAction
              streamUrl={preferredAssetDetail?.streamUrl}
              title={track.data?.title ?? "Track"}
              format={preferredFormat}
              playable={preferredAssetDetail?.playable !== false}
            />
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
            <Button
              variant="danger"
              icon={<IconTrash size={15} />}
              disabled={catalogDenied}
              onClick={() => setDeleting(true)}
            >
              Delete track
            </Button>
          </>
        }
      />

      <CatalogDeleteDialog
        kind="track"
        id={trackId}
        label={track.data?.title ?? "Track"}
        opened={deleting}
        onCancel={() => setDeleting(false)}
        onDeleted={() => navigate("/library/tracks")}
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
          <>
            <div className="tabs" role="tablist" aria-label="Track sections">
              {TRACK_TABS.map((item, index) => (
                <button
                  key={item.key}
                  type="button"
                  role="tab"
                  id={`track-tab-${item.key}`}
                  aria-selected={tab === item.key}
                  aria-controls={`track-panel-${item.key}`}
                  tabIndex={tab === item.key ? 0 : -1}
                  className={`tab${tab === item.key ? " active" : ""}`}
                  onClick={() => setTab(item.key)}
                  onKeyDown={(event) => onTabKeyDown(event, index)}
                >
                  {item.label}
                </button>
              ))}
            </div>

            <div className="split">
              <div
                className="stack"
                role="tabpanel"
                id={`track-panel-${tab}`}
                aria-labelledby={`track-tab-${tab}`}
                tabIndex={0}
              >
                {tab === "overview" ? (
                  <>
                    <Panel title="Canonical Track" icon={<IconMusic size={17} />}>
                      <div className="detail-hero track-hero">
                        <div className="cover-placeholder large" aria-hidden="true">
                          <IconMusic size={34} />
                        </div>
                        <div className="grow">
                          <h2>{track.data.title}</h2>
                          <div className="hero-meta">
                            <StatusPill
                              tone={
                                preferredAssetDetail
                                  ? preferredAssetDetail.playable
                                    ? "success"
                                    : "warning"
                                  : "neutral"
                              }
                              label={
                                preferredAssetDetail
                                  ? preferredAssetDetail.playable
                                    ? "Available"
                                    : "Not playable"
                                  : "No preferred media"
                              }
                            />
                            {preferredFormat ? (
                              <span className="chip">
                                {humanizeToken(preferredFormat)}
                              </span>
                            ) : null}
                            {track.data.favorite ? (
                              <StatusPill tone="primary" label="Favorite" />
                            ) : null}
                          </div>
                          <TrackPreview
                            key={preferredAssetDetail?.streamUrl ?? "none"}
                            streamUrl={preferredAssetDetail?.streamUrl}
                            title={track.data.title}
                            format={preferredFormat}
                            playable={previewable}
                          />
                        </div>
                      </div>
                      <KeyValueList
                        items={[
                          {
                            term: "Track ID",
                            value: <span className="mono-block">{track.data.id}</span>,
                          },
                          {
                            term: "Duration",
                            value: formatDuration(track.data.durationMs),
                          },
                          {
                            term: "Preferred media",
                            value: preferredAssetDetail ? (
                              <span>
                                {humanizeToken(preferredAssetDetail.format)} ·{" "}
                                {preferredAssetDetail.playable
                                  ? "Playable"
                                  : "Not playable"}
                              </span>
                            ) : (
                              "No preferred asset returned"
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
                            term: "Favorite",
                            value: track.data.favorite ? "Yes" : "No",
                          },
                        ]}
                      />
                      <p className="muted-block" style={{ marginTop: 10 }}>
                        The preview is an editorial aid. It streams only the
                        server-reported preferred asset, never records a play and never
                        changes catalog or preferred-media state.
                      </p>
                    </Panel>

                    <Panel
                      title="Release memberships"
                      icon={<IconDisc size={17} />}
                      flush
                    >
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
                            key: "kind",
                            header: "Kind",
                            render: (membership) =>
                              humanizeToken(membership.releaseKind ?? "—"),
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
                            render: (membership) =>
                              membership.isAddition ? "Yes" : "No",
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
                          {track.data.membershipTotal ?? 0} memberships. The list is
                          bounded by the API.
                        </p>
                      ) : null}
                    </Panel>

                    {assetsPanel}
                  </>
                ) : null}

                {tab === "curation" ? (
                  <>
                    <Panel
                      title="Correct canonical title"
                      icon={<IconCheck size={17} />}
                    >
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
                  </>
                ) : null}

                {tab === "quality" ? (
                  <>
                    <PageSectionIntro
                      title="Quality assessment"
                      detail="Scores and eligibility are returned by the server. Missing coverage is shown as unavailable, never as zero."
                    />
                    {qualityPanel}
                  </>
                ) : null}

                {tab === "locks" ? (
                  <>
                    <PageSectionIntro
                      title="Metadata and asset locks"
                      detail="Locks preserve curated values and the accepted physical asset against later automated reconciliation."
                    />
                    {locksPanel}
                  </>
                ) : null}

                {tab === "assets" ? (
                  <>
                    <Panel title="Preferred media" icon={<IconDisc size={17} />}>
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
                              The account lacks the admin_catalog capability reported by
                              the server.
                            </Notice>
                          ) : null}
                          <p className="form-note">
                            Editorial acceptance only; the server never auto-upgrades
                            preferred media. Existing media is not deleted.
                          </p>
                        </div>
                      ) : (
                        <p className="muted-block">
                          No selectable asset was returned for this Track.
                        </p>
                      )}
                    </Panel>
                    {assetsPanel}
                  </>
                ) : null}
              </div>

              <div className="stack">
                <Panel title="Editorial actions" icon={<IconExternalLink size={17} />}>
                  <div className="stack-sm">
                    <LinkButton to={`/library/tracks/${trackId}/quality`}>
                      Quality assessment
                    </LinkButton>
                    <LinkButton to={`/corrections/locks/track/${trackId}`}>
                      Metadata &amp; asset locks
                    </LinkButton>
                    <LinkButton to={`/corrections/merge?source=${trackId}`}>
                      Merge this Track into another
                    </LinkButton>
                    <LinkButton to={`/library/artwork/track/${trackId}`}>
                      Artwork management
                    </LinkButton>
                  </div>
                </Panel>

                {tab === "quality" ? null : qualityPanel}

                <Panel title="Artwork" icon={<IconDisc size={17} />}>
                  <div className="stack-sm">
                    <div className="cover-placeholder" aria-hidden="true">
                      <IconMusic size={22} />
                    </div>
                    <p className="muted-block">
                      Registered artwork is managed separately from audio. Open the
                      artwork manager to inspect or revise the current revision.
                    </p>
                    <LinkButton to={`/library/artwork/track/${trackId}`}>
                      Manage artwork
                    </LinkButton>
                  </div>
                </Panel>

                <p className="subtle tiny">
                  Canonical identity is preserved across Release memberships. This page
                  never merges recordings by title and never fabricates metadata.
                </p>
              </div>
            </div>
          </>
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

function PageSectionIntro({ title, detail }: { title: string; detail: string }) {
  return (
    <div className="section-intro">
      <h2>{title}</h2>
      <p>{detail}</p>
    </div>
  );
}

function InputPreviewAction({
  streamUrl,
  title,
  format,
  playable,
}: {
  streamUrl: string | null | undefined;
  title: string;
  format?: string | null;
  playable: boolean;
}) {
  const [open, setOpen] = useState(false);
  return (
    <div className="head-preview">
      <Button
        icon={<IconMusic size={15} />}
        onClick={() => setOpen((value) => !value)}
        aria-expanded={open}
        aria-controls="track-head-preview"
        disabled={!streamUrl || !playable}
        title={
          playable && streamUrl
            ? "Preview the preferred media asset"
            : "No playable preferred asset is available"
        }
      >
        Preview
      </Button>
      {open ? (
        <div id="track-head-preview" className="head-preview-popover">
          <TrackPreview
            key={streamUrl ?? "none"}
            streamUrl={streamUrl}
            title={title}
            format={format}
            playable={playable}
          />
        </div>
      ) : null}
    </div>
  );
}

export function TrackDetailPage() {
  const { trackId = "" } = useParams();
  usePageTitle("Track detail");
  return trackId ? <TrackDetailView trackId={trackId} /> : null;
}
