import { useEffect, useRef, useState } from "react";
import { useParams } from "react-router";
import { TextInput } from "@mantine/core";
import {
  IconAlertTriangle,
  IconPhoto,
  IconRefresh,
  IconUpload,
} from "@tabler/icons-react";
import {
  artworkVariantBase,
  fetchProviderArtwork,
  getArtworkVariant,
  getOwnerArtwork,
  getRelease,
  listOwnerArtworks,
  uploadArtwork,
} from "../../api/endpoints";
import type { ArtworkResponse, OwnerArtworkDetail } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { usePaginationConfig } from "../../shared/pagination";
import { useMutation } from "../../shared/useMutation";
import { useMaxArtworkBytes } from "../../shared/artworkLimit";
import { formatBinaryBytes } from "../../shared/format";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { toInlineImage } from "../../shared/inlineImage";
import { useToast } from "../../design-system/Toast";
import { PageHeader, Panel, Notice, KeyValueList } from "../../design-system/layout";
import { MutationError } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import { ApiError } from "../../api/errors";
import { ArtistCard, ReleaseCard } from "./CatalogCards";
import { OwnerArtworkPanel } from "./OwnerArtworkPanel";

const OWNER_KINDS = ["artist", "release", "track", "playlist", "curation"] as const;
type OwnerKind = (typeof OWNER_KINDS)[number];

function isOwnerKind(value: string): value is OwnerKind {
  return (OWNER_KINDS as readonly string[]).includes(value);
}

function isLoopbackHost(hostname: string): boolean {
  const host = hostname.toLowerCase();
  return (
    host === "localhost" || host === "127.0.0.1" || host === "::1" || host === "[::1]"
  );
}

function ArtworkPreview({ artwork }: { artwork: ArtworkResponse }) {
  const [urls, setUrls] = useState<Record<string, string>>({});
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const controller = new AbortController();
    let disposed = false;
    Promise.all(
      artwork.sizes.map(async (size) => {
        const blob = await getArtworkVariant(artwork.basePath, size, controller.signal);
        return { size, url: await toInlineImage(blob) };
      }),
    )
      .then((entries) => {
        if (disposed) return;
        setUrls(
          Object.fromEntries(entries.map((entry) => [String(entry.size), entry.url])),
        );
      })
      .catch((caught) => {
        if (disposed || (caught instanceof ApiError && caught.kind === "aborted"))
          return;
        setError("The artwork image could not be loaded.");
      });
    return () => {
      disposed = true;
      controller.abort();
    };
  }, [artwork.basePath, artwork.revision, artwork.sizes]);

  return (
    <div className="stack-sm">
      {error ? (
        <Notice tone="warning" title="Preview unavailable">
          {error}
        </Notice>
      ) : null}
      <div className="button-row" style={{ alignItems: "flex-start" }}>
        {artwork.sizes.map((size) => (
          <figure key={size} style={{ margin: 0 }}>
            {urls[String(size)] ? (
              <img
                src={urls[String(size)]}
                width={Math.min(size, 160)}
                height={Math.min(size, 160)}
                alt={`Artwork derivative at ${size} pixels`}
                style={{
                  border: "1px solid var(--border)",
                  borderRadius: 8,
                  objectFit: "cover",
                }}
              />
            ) : (
              <div
                className="skeleton"
                style={{
                  width: Math.min(size, 160),
                  height: Math.min(size, 160),
                  margin: 0,
                }}
              />
            )}
            <figcaption
              className="tiny subtle"
              style={{ textAlign: "center", marginTop: 4 }}
            >
              {size}px
            </figcaption>
          </figure>
        ))}
      </div>
      <KeyValueList
        items={[
          {
            term: "Artwork id",
            value: <span className="mono-block">{artwork.id}</span>,
          },
          { term: "Revision", value: artwork.revision },
          { term: "Source size", value: `${artwork.width} × ${artwork.height}` },
          { term: "Derivatives", value: artwork.sizes.join(", ") },
          {
            term: "Base path",
            value: <span className="mono-block">{artwork.basePath}</span>,
          },
        ]}
      />
    </div>
  );
}

function previewFromDetail(detail: OwnerArtworkDetail): ArtworkResponse {
  return {
    id: detail.id,
    revision: detail.revision,
    width: detail.width,
    height: detail.height,
    sizes: detail.derivatives
      .map((derivative) => derivative.width)
      .sort((first, second) => first - second),
    basePath: artworkVariantBase(detail.id, detail.revision),
  };
}

function OwnerArtworkInventory({
  ownerKind,
  ownerId,
  reloadToken,
  onCurrent,
}: {
  ownerKind: OwnerKind;
  ownerId: string;
  reloadToken: number;
  onCurrent: (artwork: ArtworkResponse) => void;
}) {
  const { defaultPageSize } = usePaginationConfig();
  const supported =
    ownerKind === "artist" ||
    ownerKind === "release" ||
    ownerKind === "track" ||
    ownerKind === "curation";
  const [selected, setSelected] = useState<string | null>(null);
  const inventory = useApiResource(
    (signal) =>
      supported
        ? listOwnerArtworks({ ownerKind, ownerId }, defaultPageSize, null, signal)
        : Promise.resolve({ items: [], nextCursor: null }),
    `owner-artwork:${ownerKind}:${ownerId}:${defaultPageSize}:${reloadToken}`,
  );
  const primary = useApiResource(
    (signal) =>
      supported
        ? listOwnerArtworks({ ownerKind, ownerId, current: "primary" }, 1, null, signal)
        : Promise.resolve({ items: [], nextCursor: null }),
    `owner-artwork-current:${ownerKind}:${ownerId}:${reloadToken}`,
  );
  const detail = useApiResource(
    (signal) => getOwnerArtwork(selected ?? "", signal),
    `owner-artwork-detail:${selected ?? "none"}`,
    { enabled: Boolean(selected) },
  );
  const onCurrentRef = useRef(onCurrent);
  useEffect(() => {
    onCurrentRef.current = onCurrent;
  });
  // Cold load: surface the current revision to the preview panel. The pinned
  // contract publishes owner-scoped artwork list/detail, so existing artwork
  // is never invisible after a refresh.
  useEffect(() => {
    const current = (primary.data?.items ?? []).find((item) => item.current);
    if (!current) return;
    let cancelled = false;
    getOwnerArtwork(current.id)
      .then((resolved) => {
        if (!cancelled && resolved.current && resolved.derivativeCount > 0) {
          onCurrentRef.current(previewFromDetail(resolved));
        }
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [primary.data]);

  if (!supported) {
    return (
      <Notice tone="info" title="Owner inventory not published for this owner kind">
        The native owner-artwork read supports artist, release and Track owners. This
        owner kind only has upload/fetch operations in the pinned contract.
      </Notice>
    );
  }
  return (
    <div className="stack-sm">
      {inventory.status === "error" ? (
        <MutationError error={inventory.error} onReRead={inventory.reload} />
      ) : null}
      {inventory.data && inventory.data.items.length === 0 ? (
        <p className="muted-block">No artwork revision was returned for this owner.</p>
      ) : null}
      {(inventory.data?.items ?? []).map((item) => (
        <div className="row-between" key={item.id}>
          <button
            type="button"
            className="btn ghost"
            onClick={() => setSelected(item.id)}
          >
            Revision {item.revision} · {item.sourceKind} · {item.width}×{item.height}
          </button>
          <span className="button-row" style={{ gap: 6 }}>
            {item.current ? <span className="status primary">Current</span> : null}
            <span className="status neutral">{item.derivativeCount} derivatives</span>
          </span>
        </div>
      ))}
      {detail.data ? (
        <KeyValueList
          items={[
            {
              term: "Original",
              value: `${detail.data.sourceKind} · ${detail.data.mediaType} · ${detail.data.byteSize} bytes`,
            },
            {
              term: "Relative path",
              value: <span className="mono-block">{detail.data.relativePath}</span>,
            },
            {
              term: "Derivatives",
              value:
                detail.data.derivatives.length > 0
                  ? detail.data.derivatives
                      .map(
                        (derivative) =>
                          `${derivative.width}px ${derivative.format} (${derivative.recipe})`,
                      )
                      .join(", ")
                  : "None",
            },
          ]}
        />
      ) : null}
      <Button
        icon={<IconRefresh size={14} />}
        onClick={inventory.reload}
        pending={inventory.refreshing}
      >
        Re-read inventory
      </Button>
    </div>
  );
}

export function ArtworkPage() {
  const params = useParams();
  const ownerKind = params.ownerKind ?? "";
  const ownerId = params.ownerId ?? "";
  usePageTitle("Artwork Management");
  const capabilities = useCapabilities();
  const maxArtworkBytes = useMaxArtworkBytes();
  const maxArtworkLabel =
    maxArtworkBytes === null ? null : formatBinaryBytes(maxArtworkBytes);
  const catalogDenied = capabilities.check("admin_catalog") === "denied";
  const { notify } = useToast();
  const [file, setFile] = useState<File | null>(null);
  const [fileError, setFileError] = useState<string | null>(null);
  const [artwork, setArtwork] = useState<ArtworkResponse | null>(null);
  const [confirmUpload, setConfirmUpload] = useState(false);
  const [checkingCurrent, setCheckingCurrent] = useState(false);
  const [replaceRevision, setReplaceRevision] = useState<number | null>(null);
  const [inventoryToken, setInventoryToken] = useState(0);
  const [providerUrl, setProviderUrl] = useState("");
  const [urlError, setUrlError] = useState<string | null>(null);
  const releaseContext = useApiResource(
    (signal) => getRelease(ownerId, signal),
    `artwork-release:${ownerId}`,
    {
      enabled: ownerKind === "release" && isOwnerKind(ownerKind) && ownerId.length > 0,
    },
  );
  const upload = useMutation(
    (input: { blob: Blob; type: "image/jpeg" | "image/png" | "image/webp" }) =>
      uploadArtwork(ownerKind, ownerId, input.blob, input.type),
  );
  const fetchProvider = useMutation((url: string) =>
    fetchProviderArtwork(ownerKind, ownerId, url),
  );

  async function requestUpload() {
    if (!file) return;
    setCheckingCurrent(true);
    try {
      if (isOwnerKind(ownerKind) && ownerKind !== "playlist") {
        const currentPrimary = await listOwnerArtworks(
          { ownerKind, ownerId, current: "primary" },
          1,
          null,
        );
        const primaryItem = currentPrimary.items[0];
        if (primaryItem) {
          setReplaceRevision(primaryItem.revision);
          setConfirmUpload(true);
        } else {
          void runUpload();
        }
      } else {
        void runUpload();
      }
    } catch {
      // If the authoritative read fails, warn rather than replace silently.
      setConfirmUpload(true);
    } finally {
      setCheckingCurrent(false);
    }
  }

  async function runUpload() {
    if (!file) return;
    const result = await upload.run({
      blob: file,
      type:
        file.type === "image/png"
          ? "image/png"
          : file.type === "image/webp"
            ? "image/webp"
            : "image/jpeg",
    });
    if (result) {
      setArtwork(result);
      setInventoryToken((token) => token + 1);
      notify({
        tone: "success",
        title: "Artwork uploaded",
        message: `Revision ${result.revision}.`,
      });
    }
  }

  if (!isOwnerKind(ownerKind)) {
    return (
      <>
        <PageHeader title="Artwork Management" />
        <Notice tone="danger" title="Unsupported owner kind">
          The route accepts only <span className="mono">{OWNER_KINDS.join(", ")}</span>.
          Received <span className="mono">{ownerKind || "none"}</span>.
        </Notice>
      </>
    );
  }

  const ownerLink =
    ownerKind === "track"
      ? `/library/tracks/${ownerId}`
      : ownerKind === "release"
        ? `/library/releases/${ownerId}`
        : ownerKind === "artist"
          ? `/library/artists/${ownerId}`
          : ownerKind === "curation"
            ? `/library/curations/${ownerId}`
            : null;

  return (
    <>
      <PageHeader
        title={
          releaseContext.data
            ? `Artwork · ${releaseContext.data.title}`
            : "Artwork Management"
        }
        description={`Manage revisioned artwork for one ${ownerKind}. Uploads are real image bytes; the server writes derivatives through the storage boundary.`}
        actions={
          <>
            {ownerLink ? <LinkButton to={ownerLink}>Open owner</LinkButton> : null}
            <LinkButton to="/library/artwork/maintenance">Maintenance</LinkButton>
          </>
        }
      />
      {releaseContext.data ? (
        <div className="button-row" style={{ alignItems: "stretch", marginBottom: 16 }}>
          <ArtistCard
            artist={releaseContext.data.mainArtist}
            to={`/library/artists/${releaseContext.data.mainArtist.id}`}
          />
          <ReleaseCard
            release={releaseContext.data}
            trackCount={releaseContext.data.trackCount}
            runtimeMs={releaseContext.data.runtimeMs}
            runtimeKnownTrackCount={releaseContext.data.runtimeKnownTrackCount}
            to={`/library/releases/${releaseContext.data.id}`}
          />
        </div>
      ) : null}
      <Notice tone="info" title="Owner-scoped artwork">
        The API lists and reads artwork scoped to this owner, so the current revision
        loads automatically; uploads and fetched images create the next revision. There
        is no cross-owner artwork inventory, and the server enforces URL, redirect, size
        and optional provider-allowlist rules.
      </Notice>
      {catalogDenied ? (
        <Notice tone="warning" title="Artwork editing is restricted">
          The server reports that this account lacks{" "}
          <span className="mono">admin_catalog</span>.
        </Notice>
      ) : null}
      {ownerKind !== "playlist" && ownerKind !== "curation" ? (
        <Panel title="Find, review and restore" icon={<IconPhoto size={17} />}>
          <OwnerArtworkPanel
            ownerKind={ownerKind}
            ownerId={ownerId}
            reloadToken={inventoryToken}
          />
        </Panel>
      ) : null}
      <div className="split">
        <div className="stack">
          <Panel title="Upload artwork" icon={<IconUpload size={17} />}>
            <div className="field">
              <label htmlFor="artwork-file">Image file</label>
              <input
                id="artwork-file"
                type="file"
                accept="image/jpeg,image/png,image/webp"
                disabled={catalogDenied}
                onChange={(event) => {
                  setFileError(null);
                  const selected = event.currentTarget.files?.[0] ?? null;
                  if (!selected) {
                    setFile(null);
                    return;
                  }
                  if (
                    selected.type !== "image/jpeg" &&
                    selected.type !== "image/png" &&
                    selected.type !== "image/webp"
                  ) {
                    setFileError("Only JPEG, PNG and WebP images are accepted.");
                    setFile(null);
                    return;
                  }
                  if (selected.size === 0) {
                    setFileError("The file must not be empty.");
                    setFile(null);
                    return;
                  }
                  if (maxArtworkBytes !== null && selected.size > maxArtworkBytes) {
                    setFileError(
                      `The file must be between 1 byte and ${maxArtworkLabel}.`,
                    );
                    setFile(null);
                    return;
                  }
                  setFile(selected);
                }}
              />
              <small>
                JPEG, PNG or WebP
                {maxArtworkLabel
                  ? `, 1 byte–${maxArtworkLabel}`
                  : ", within the server's configured maximum"}
                . The browser uploads the selected bytes directly to the API.
              </small>
            </div>
            {fileError ? (
              <Notice
                tone="danger"
                icon={<IconAlertTriangle size={16} />}
                title="File rejected"
              >
                {fileError}
              </Notice>
            ) : null}
            {upload.error ? <MutationError error={upload.error} /> : null}
            <div className="button-row">
              <Button
                variant="primary"
                icon={<IconUpload size={15} />}
                pending={upload.pending || checkingCurrent}
                disabled={!file || catalogDenied || checkingCurrent}
                onClick={() => {
                  void requestUpload();
                }}
              >
                Upload artwork
              </Button>
            </div>
          </Panel>

          <ConfirmDialog
            opened={confirmUpload}
            title="Replace current artwork?"
            intro="Uploading a file replaces the current artwork as a new revision."
            entity={
              artwork || replaceRevision !== null
                ? {
                    label: "Current revision",
                    value: String(artwork?.revision ?? replaceRevision),
                  }
                : undefined
            }
            consequence="The old revision remains available and can be restored later. A later upload or edit still wins."
            confirmLabel="Upload replacement"
            destructive
            pending={upload.pending}
            error={upload.error}
            onCancel={() => setConfirmUpload(false)}
            onConfirm={() => {
              setConfirmUpload(false);
              void runUpload();
            }}
          />

          <Panel title="Fetch from an image URL" icon={<IconPhoto size={17} />}>
            <div className="field">
              <label htmlFor="artwork-url">Image URL</label>
              <TextInput
                id="artwork-url"
                value={providerUrl}
                onChange={(event) => {
                  setProviderUrl(event.currentTarget.value);
                  setUrlError(null);
                }}
                placeholder="https://…"
                disabled={catalogDenied}
                aria-invalid={urlError ? true : undefined}
              />
              <small>
                The server fetches public HTTPS image URLs with private-address
                protections, a
                {maxArtworkLabel
                  ? ` ${maxArtworkLabel} image-size limit`
                  : " configured image-size limit"}{" "}
                and redirects disabled. A configured provider allowlist restricts which
                hosts may be used.
              </small>
            </div>
            {urlError ? (
              <span className="field-error" role="alert">
                {urlError}
              </span>
            ) : null}
            {fetchProvider.error ? <MutationError error={fetchProvider.error} /> : null}
            <div className="button-row">
              <Button
                pending={fetchProvider.pending}
                disabled={catalogDenied}
                onClick={async () => {
                  let parsed: URL;
                  try {
                    parsed = new URL(providerUrl);
                  } catch {
                    setUrlError("Enter a valid absolute http(s) URL.");
                    return;
                  }
                  if (
                    parsed.protocol !== "https:" &&
                    !(parsed.protocol === "http:" && isLoopbackHost(parsed.hostname))
                  ) {
                    setUrlError(
                      "Only public HTTPS image URLs are accepted (loopback HTTP is allowed for local testing).",
                    );
                    return;
                  }
                  const result = await fetchProvider.run(parsed.toString());
                  if (result) {
                    setArtwork(result);
                    setInventoryToken((token) => token + 1);
                    notify({
                      tone: "success",
                      title: "Artwork fetched",
                      message: `Revision ${result.revision}.`,
                    });
                  }
                }}
              >
                Fetch artwork
              </Button>
            </div>
          </Panel>
        </div>

        <div className="stack">
          <Panel title="Artwork" icon={<IconPhoto size={17} />}>
            {artwork ? (
              <ArtworkPreview
                key={`${artwork.id}:${artwork.revision}`}
                artwork={artwork}
              />
            ) : (
              <div className="inspector-empty">
                This owner has no current artwork yet. Upload a JPEG, PNG or WebP to
                create revision 1.
              </div>
            )}
          </Panel>
          <Panel title="Owner">
            <KeyValueList
              items={[
                { term: "Owner kind", value: ownerKind },
                {
                  term: "Owner id",
                  value: <span className="mono-block">{ownerId}</span>,
                },
                { term: "Upload endpoint", value: `adminUploadArtwork` },
                { term: "Fetch endpoint", value: `adminFetchProviderArtwork` },
              ]}
            />
          </Panel>
          <Panel title="Owner artwork inventory" icon={<IconPhoto size={17} />}>
            <OwnerArtworkInventory
              key={`${ownerKind}:${ownerId}`}
              ownerKind={ownerKind}
              ownerId={ownerId}
              reloadToken={inventoryToken}
              onCurrent={(resolved) => setArtwork((current) => current ?? resolved)}
            />
          </Panel>
        </div>
      </div>
    </>
  );
}
