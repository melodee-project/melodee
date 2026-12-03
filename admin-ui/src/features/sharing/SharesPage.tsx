import { useEffect, useMemo, useState } from "react";
import { NumberInput, Select, Stack, TextInput } from "@mantine/core";
import { IconLink, IconPlus, IconRefresh, IconUserPlus } from "@tabler/icons-react";
import {
  createShare,
  listPlaylists,
  listShares,
  revokeShare,
  searchCatalog,
} from "../../api/endpoints";
import type {
  Playlist,
  ShareCreated,
  ShareSummary,
  ShareTargetKind,
} from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import { PageHeader, Panel, Notice, StatusPill } from "../../design-system/layout";
import {
  AsyncBoundary,
  EmptyState,
  MutationError,
} from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import { SecretReveal } from "../../design-system/Disclosure";
import { formatDateTime } from "../../shared/format";

const KIND_LABEL: Record<ShareTargetKind, string> = {
  track: "Track",
  release: "Release",
  playlist: "Playlist",
};

const KIND_OPTIONS = [
  { value: "track", label: "Track" },
  { value: "release", label: "Release" },
  { value: "playlist", label: "Playlist" },
];

const EXPIRY_OPTIONS = [
  { value: "1", label: "1 day" },
  { value: "7", label: "7 days" },
  { value: "30", label: "30 days" },
  { value: "90", label: "90 days" },
];

interface TargetOption {
  value: string;
  label: string;
}

function expiryState(
  share: ShareSummary,
  now: number,
): "active" | "expired" | "revoked" {
  if (share.revoked) return "revoked";
  if (share.expiresAtMillis <= now) return "expired";
  return "active";
}

const COLUMNS = (
  now: number,
  onRevoke: (share: ShareSummary) => void,
): ReadonlyArray<Column<ShareSummary>> => [
  {
    key: "title",
    header: "Shared item",
    render: (share) => <span className="row-strong">{share.title ?? "Untitled"}</span>,
  },
  {
    key: "kind",
    header: "Type",
    render: (share) => KIND_LABEL[share.targetKind],
  },
  {
    key: "expires",
    header: "Expires",
    render: (share) => formatDateTime(share.expiresAtMillis),
  },
  {
    key: "uses",
    header: "Opens",
    render: (share) =>
      share.maxUses === null || share.maxUses === undefined
        ? `${share.useCount}`
        : `${share.useCount} of ${share.maxUses}`,
  },
  {
    key: "state",
    header: "State",
    render: (share) => {
      const state = expiryState(share, now);
      return state === "active" ? (
        <StatusPill tone="success" label="Active" />
      ) : state === "expired" ? (
        <StatusPill tone="warning" label="Expired" />
      ) : (
        <StatusPill tone="neutral" label="Revoked" />
      );
    },
  },
  {
    key: "action",
    header: <span className="visually-hidden">Action</span>,
    render: (share) =>
      share.revoked ? null : (
        <Button compact variant="danger" onClick={() => onRevoke(share)}>
          Revoke
        </Button>
      ),
  },
];

export function SharesPage() {
  usePageTitle("Shares");
  const { notify } = useToast();
  const [now, setNow] = useState(() => Date.now());
  const [kind, setKind] = useState<ShareTargetKind>("track");
  const [query, setQuery] = useState("");
  const [searchResults, setSearchResults] = useState<{
    query: string;
    tracks: TargetOption[];
    releases: TargetOption[];
  } | null>(null);
  const [playlists, setPlaylists] = useState<Playlist[]>([]);
  const [targetId, setTargetId] = useState<string | null>(null);
  const [expiresInDays, setExpiresInDays] = useState("30");
  const [maxUses, setMaxUses] = useState<number | string>("");
  const [created, setCreated] = useState<ShareCreated | null>(null);
  const [createdTarget, setCreatedTarget] = useState("");
  const [revokeTarget, setRevokeTarget] = useState<ShareSummary | null>(null);
  const shares = useApiResource((signal) => listShares(signal), "shares");
  const create = useMutation(createShare);
  const revoke = useMutation(revokeShare);

  useEffect(() => {
    const trimmed = query.trim();
    if (kind === "playlist") {
      const controller = new AbortController();
      void listPlaylists(100, null, controller.signal)
        .then((page) => {
          if (!controller.signal.aborted) setPlaylists(page.items);
        })
        .catch(() => undefined);
      return () => controller.abort();
    }
    if (trimmed.length < 2) return;
    const controller = new AbortController();
    const timer = window.setTimeout(() => {
      void searchCatalog(trimmed, 10, controller.signal)
        .then((result) => {
          if (controller.signal.aborted) return;
          setSearchResults({
            query: trimmed,
            tracks: result.tracks.map((track) => ({
              value: track.id,
              label: track.title,
            })),
            releases: result.releases.map((release) => ({
              value: release.id,
              label: release.title,
            })),
          });
        })
        .catch(() => undefined);
    }, 250);
    return () => {
      window.clearTimeout(timer);
      controller.abort();
    };
  }, [kind, query]);

  const playlistOptions = useMemo<TargetOption[]>(() => {
    const trimmed = query.trim().toLowerCase();
    return playlists
      .filter((playlist) => playlist.title.toLowerCase().includes(trimmed))
      .slice(0, 20)
      .map((playlist) => ({ value: playlist.id, label: playlist.title }));
  }, [playlists, query]);

  const trimmedQuery = query.trim();
  const freshSearch =
    searchResults && searchResults.query === trimmedQuery ? searchResults : null;
  const options =
    kind === "track"
      ? (freshSearch?.tracks ?? [])
      : kind === "release"
        ? (freshSearch?.releases ?? [])
        : playlistOptions;
  const selected = options.find((option) => option.value === targetId) ?? null;

  const resetTarget = () => {
    setTargetId(null);
    setQuery("");
  };

  const changeKind = (value: string | null) => {
    if (value !== "track" && value !== "release" && value !== "playlist") return;
    setKind(value);
    resetTarget();
  };

  const submit = async () => {
    if (!selected) return;
    const days = Number.parseInt(expiresInDays, 10);
    const uses = typeof maxUses === "number" ? maxUses : undefined;
    const result = await create.run({
      targetKind: kind,
      targetId: selected.value,
      expiresInDays: days,
      maxUses: uses && uses > 0 ? uses : undefined,
    });
    if (result) {
      setCreated(result);
      setCreatedTarget(`${KIND_LABEL[kind]} · ${selected.label}`);
      notify({ tone: "success", title: "Share created" });
      resetTarget();
      shares.reload();
    }
  };

  return (
    <>
      <PageHeader
        title="Shares"
        description="Create and revoke private links that let one person play a Track, Release or Playlist you own. A link never opens the rest of the library."
        actions={
          <Button
            icon={<IconRefresh size={15} />}
            onClick={() => {
              setNow(Date.now());
              shares.reload();
            }}
            pending={shares.refreshing}
          >
            Refresh
          </Button>
        }
      />
      <Notice
        tone="info"
        icon={<IconUserPlus size={16} />}
        title="Links are shown once"
      >
        The recipient link contains a private token and is shown only when the share is
        created. Store it somewhere safe; anyone with the link can play the shared items
        until it expires or you revoke it. This page never saves the link in the
        browser.
      </Notice>

      {created ? (
        <SecretReveal
          title="Share link created"
          value={`${window.location.origin}/auth/share/${created.token}`}
          hint={`${createdTarget} · expires ${formatDateTime(created.expiresAtMillis)}`}
          onDismiss={() => setCreated(null)}
        />
      ) : null}

      <div className="split">
        <Panel title="Your shares" icon={<IconLink size={17} />} flush>
          <AsyncBoundary
            status={shares.status}
            error={shares.error}
            data={shares.data}
            onRetry={shares.reload}
            isEmpty={(shares.data?.length ?? 0) === 0 && shares.status === "ready"}
            emptyTitle="No shares yet"
            emptyBody="Create a share to give one person a private link to a Track, Release or Playlist."
            stale={shares.stale}
            updatedAt={shares.updatedAt}
            forbiddenCapability="catalog read"
          >
            <DataTable
              rows={shares.data ?? []}
              columns={COLUMNS(now, setRevokeTarget)}
              rowKey={(share) => share.id}
              caption="Shares you created"
              minWidth={820}
              empty={<EmptyState title="No shares yet" />}
              footer={
                <span className="muted small">
                  The server lists the most recent 100 shares for your account.
                </span>
              }
            />
          </AsyncBoundary>
        </Panel>

        <Panel title="Create a share" icon={<IconPlus size={17} />}>
          <Stack gap="sm">
            <Select
              label="Share a"
              data={KIND_OPTIONS}
              value={kind}
              onChange={changeKind}
              allowDeselect={false}
            />
            <TextInput
              label={
                kind === "playlist"
                  ? "Find your Playlist"
                  : `Find a ${KIND_LABEL[kind]}`
              }
              description={
                kind === "playlist"
                  ? "Only Playlists you own can be shared."
                  : "Search the catalog by title, then choose the exact item."
              }
              value={query}
              onChange={(event) => {
                setQuery(event.currentTarget.value);
                setTargetId(null);
              }}
              maxLength={200}
              autoComplete="off"
            />
            <div className="field">
              <span className="field-label" id="share-target-label">
                Choose the item
              </span>
              {options.length === 0 ? (
                <p className="muted small" aria-live="polite">
                  {query.trim().length < 2 && kind !== "playlist"
                    ? "Type at least two characters to search."
                    : "No matching item."}
                </p>
              ) : (
                <Stack gap={4} role="group" aria-labelledby="share-target-label">
                  {options.map((option) => (
                    <Button
                      key={option.value}
                      variant={targetId === option.value ? "primary" : "ghost"}
                      aria-pressed={targetId === option.value}
                      onClick={() => setTargetId(option.value)}
                    >
                      {option.label}
                    </Button>
                  ))}
                </Stack>
              )}
            </div>
            <Select
              label="Link expires in"
              data={EXPIRY_OPTIONS}
              value={expiresInDays}
              onChange={(value) => setExpiresInDays(value ?? "30")}
              allowDeselect={false}
            />
            <NumberInput
              label="Maximum opens (optional)"
              description="Leave empty for no limit. Opening the link to view the list counts as one open."
              value={maxUses}
              onChange={setMaxUses}
              min={1}
              max={100000}
              allowDecimal={false}
            />
            {create.error ? <MutationError error={create.error} /> : null}
            <div className="button-row">
              <Button
                variant="primary"
                icon={<IconPlus size={15} />}
                disabled={!selected}
                pending={create.pending}
                onClick={() => void submit()}
              >
                Create share
              </Button>
            </div>
            <p className="form-note">
              The recipient page plays only the Tracks in this share. Expiry and
              revocation are enforced by the server.
            </p>
          </Stack>
        </Panel>
      </div>

      <ConfirmDialog
        opened={revokeTarget !== null}
        title="Revoke this share"
        intro="Immediately stop the recipient link. Anyone using it will see that the link is no longer available."
        entity={{
          label: "Share",
          value: revokeTarget?.title ?? "",
          detail: revokeTarget
            ? `${KIND_LABEL[revokeTarget.targetKind]} · created ${formatDateTime(revokeTarget.createdAtMillis)}`
            : undefined,
        }}
        requirePhrase="REVOKE"
        confirmLabel="Revoke share"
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
            notify({ tone: "success", title: "Share revoked" });
            setRevokeTarget(null);
            shares.reload();
          }
        }}
        onResolveConflict={() => {
          shares.reload();
          setRevokeTarget(null);
        }}
      />
    </>
  );
}
