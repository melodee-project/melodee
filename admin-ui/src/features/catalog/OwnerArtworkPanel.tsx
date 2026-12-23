import {
  forgetOwnerArtworkSearch,
  readOwnerArtworkSearch,
  rememberOwnerArtworkSearch,
} from "../../shared/artwork-search";
import { useEffect, useMemo, useRef, useState } from "react";
import { NavLink, useSearchParams } from "react-router";
import { IconPhoto, IconRefresh, IconRestore, IconSearch } from "@tabler/icons-react";
import {
  artworkVariantBase,
  cancelArtworkSearch,
  getArtworkAlternatives,
  getArtworkSearch,
  getArtworkVariant,
  getOwnerArtwork,
  getOwnerIdentity,
  listArtworkExclusions,
  listOwnerArtworks,
  ownerArtworkUrl,
  restoreArtwork,
  revokeArtworkExclusion,
  searchArtworkAlternatives,
  selectArtworkAlternative,
  submitArtworkSearch,
} from "../../api/endpoints";
import { ApiError } from "../../api/errors";
import type {
  ArtworkAlternative,
  ArtworkSearchTarget,
  OwnerArtwork,
} from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { usePaginationConfig } from "../../shared/pagination";
import { toInlineImage } from "../../shared/inlineImage";
import { MutationError } from "../../design-system/AsyncBoundary";
import { Button } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";

export type ArtworkOwnerKind = "artist" | "release" | "track";

const REASONS = [
  { value: "", label: "No reason (keep image eligible)" },
  { value: "incorrect", label: "Incorrect image" },
  { value: "poor_quality", label: "Poor quality" },
  { value: "different_image", label: "Different image" },
] as const;
type ReplacementReason = (typeof REASONS)[number]["value"];

function terminal(status: string | undefined): boolean {
  return status === "completed" || status === "cancelled" || status === "failed";
}

function targetSummary(target: ArtworkSearchTarget | undefined): string | null {
  if (!target) return null;
  if (target.state === "pending") return "Queued for the artwork worker";
  if (target.state === "running") return "Looking for a qualified image";
  if (target.state === "succeeded") {
    return `${target.intent === "fill" ? "Filled" : "Replaced"}${
      target.provider ? ` from ${target.provider}` : ""
    } · revision ${target.resultRevision ?? "?"}`;
  }
  if (target.state === "needs_review") {
    return `Needs review · ${target.outcomeCode ?? "operator decision required"}`;
  }
  if (target.state === "cancelled") return "Cancelled";
  if (target.state === "failed") {
    return `Not changed · ${target.outcomeCode ?? "lookup failed"}${
      target.nextAttemptAtMillis
        ? ` · retry after ${new Date(target.nextAttemptAtMillis).toLocaleString()}`
        : ""
    }`;
  }
  return `No change · ${target.outcomeCode ?? target.state}`;
}

function GalleryThumb({
  item,
  selected,
  onToggle,
}: {
  item: OwnerArtwork;
  selected: boolean;
  onToggle: () => void;
}) {
  const detail = useApiResource(
    (signal) => getOwnerArtwork(item.id, signal),
    `artist-gallery-detail:${item.id}:${item.revision}`,
  );
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    const resolved = detail.data;
    if (!resolved || resolved.derivativeCount === 0) return;
    const size = resolved.derivatives.reduce(
      (best, derivative) => (derivative.width > best ? derivative.width : best),
      250,
    );
    let cancelled = false;
    getArtworkVariant(artworkVariantBase(resolved.id, resolved.revision), size)
      .then((blob) => toInlineImage(blob))
      .then((value) => {
        if (!cancelled) setSrc(value);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [detail.data]);
  return (
    <label
      className="gallery-thumb"
      style={{
        display: "flex",
        flexDirection: "column",
        gap: 4,
        width: 112,
        cursor: "pointer",
      }}
    >
      <input
        type="checkbox"
        checked={selected}
        onChange={onToggle}
        aria-label={`Select gallery image ${item.id} ${item.purpose}`}
      />
      {src ? (
        <img
          src={src}
          alt={`Gallery ${item.purpose} revision ${item.revision}`}
          width={112}
          height={112}
          style={{
            width: 112,
            height: 112,
            objectFit: "cover",
            border: "1px solid var(--border)",
            borderRadius: 6,
          }}
        />
      ) : (
        <span
          aria-hidden="true"
          style={{
            width: 112,
            height: 112,
            border: "1px solid var(--border)",
            borderRadius: 6,
            display: "block",
          }}
        />
      )}
      <span className="tiny subtle">
        {item.purpose.replaceAll("_", " ")} · rev {item.revision}
      </span>
    </label>
  );
}

/**
 * The owner's current artwork image, or an explicit no-artwork placeholder.
 * The owner-scoped list/detail reads are the authoritative source; the panel
 * never synthesizes or guesses an image. Rendered as a `data:` URI because the
 * Admin UI CSP `img-src 'self' data:` refuses `blob:` sources.
 */
export function OwnerArtworkPanel({
  ownerKind,
  ownerId,
  reloadToken = 0,
}: {
  ownerKind: ArtworkOwnerKind;
  ownerId: string;
  reloadToken?: number;
}) {
  const { defaultPageSize } = usePaginationConfig();
  const inventory = useApiResource(
    (signal) =>
      listOwnerArtworks({ ownerKind, ownerId }, defaultPageSize, null, signal),
    `owner-artwork-panel:${ownerKind}:${ownerId}:${defaultPageSize}:${reloadToken}`,
  );
  const items = inventory.data?.items ?? [];
  const currentPrimary = useApiResource(
    (signal) =>
      listOwnerArtworks({ ownerKind, ownerId, current: "primary" }, 1, null, signal),
    `owner-artwork-current-primary:${ownerKind}:${ownerId}:${reloadToken}`,
  );
  const current =
    currentPrimary.data?.items[0] ??
    items.find((item) => item.current && item.role === "primary");
  const primaryHistory = useApiResource(
    (signal) =>
      ownerKind === "track"
        ? Promise.resolve({ items: [], nextCursor: null })
        : listOwnerArtworks(
            { ownerKind, ownerId, role: "primary" },
            defaultPageSize,
            null,
            signal,
          ),
    `owner-artwork-primary-history:${ownerKind}:${ownerId}:${defaultPageSize}:${reloadToken}`,
  );
  const identity = useApiResource(
    (signal) =>
      ownerKind === "track"
        ? Promise.resolve({ resolution: null })
        : getOwnerIdentity(ownerKind, ownerId, signal),
    `owner-artwork-identity:${ownerKind}:${ownerId}:${reloadToken}`,
  );
  const detail = useApiResource(
    (signal) => getOwnerArtwork(current?.id ?? "", signal),
    `owner-artwork-panel-detail:${current?.id ?? "none"}:${reloadToken}`,
    { enabled: Boolean(current) },
  );
  const [image, setImage] = useState<{ key: string; src: string } | null>(null);
  const [errorKey, setErrorKey] = useState<string | null>(null);
  const [reason, setReason] = useState<ReplacementReason>("");
  const [submitting, setSubmitting] = useState(false);
  const [manualReplaceConfirm, setManualReplaceConfirm] = useState(false);
  const [actionError, setActionError] = useState<ApiError | null>(null);
  const [restoringId, setRestoringId] = useState<string | null>(null);
  const [revokingExclusionId, setRevokingExclusionId] = useState<string | null>(null);
  const [searchParams, setSearchParams] = useSearchParams();
  const localSearchId = searchParams.get("artworkSearch");
  const gallerySearchId = searchParams.get("artworkGallery");
  const [selectedGallery, setSelectedGallery] = useState<
    Record<
      string,
      {
        id: string;
        revision: number;
        purpose: "artist_portrait" | "artist_logo";
      }
    >
  >({});
  const [galleryReason, setGalleryReason] = useState<ReplacementReason>("");
  const [galleryConfirm, setGalleryConfirm] = useState(false);
  const [gallerySubmitting, setGallerySubmitting] = useState(false);
  const searchIdempotencyKey = useRef<string | null>(null);
  const galleryIdempotencyKey = useRef<string | null>(null);
  const [alternativeRequestId, setAlternativeRequestId] = useState<string | null>(null);
  const [alternativeSubmitting, setAlternativeSubmitting] = useState(false);
  const [alternativeSelecting, setAlternativeSelecting] = useState<string | null>(null);
  const [alternativeError, setAlternativeError] = useState<ApiError | null>(null);
  const alternativeRequest = useApiResource(
    (signal) => getArtworkAlternatives(alternativeRequestId ?? "", signal),
    `owner-artwork-alternative-request:${alternativeRequestId ?? "none"}`,
    { enabled: Boolean(alternativeRequestId) },
  );
  const alternativeStatus = alternativeRequest.data?.status;
  const alternatives = alternativeRequest.data?.items ?? [];
  const alternativeDiagnostics = alternativeRequest.data?.diagnostics ?? [];
  const alternativeSearching = alternativeSubmitting || alternativeStatus === "pending";

  const search = useApiResource(
    (signal) => getArtworkSearch(localSearchId ?? "", 200, null, signal),
    `owner-artwork-search:${localSearchId ?? "none"}`,
    { enabled: Boolean(localSearchId) },
  );
  const searchStatus = search.data?.status;
  const gallerySearch = useApiResource(
    (signal) => getArtworkSearch(gallerySearchId ?? "", 100, null, signal),
    `owner-artwork-gallery-search:${gallerySearchId ?? "none"}`,
    { enabled: Boolean(gallerySearchId) },
  );
  const galleryStatus = gallerySearch.data?.status;
  const exclusions = useApiResource(
    (signal) =>
      listArtworkExclusions(ownerKind as "artist" | "release", ownerId, signal),
    `owner-artwork-exclusions:${ownerKind}:${ownerId}:${reloadToken}`,
    { enabled: ownerKind !== "track" },
  );

  // A recent request stays visible across navigation: the URL carries it while
  // on the page, and a per-owner local record restores it on return until the
  // operator dismisses it. Poll only while the server says it is outstanding.
  useEffect(() => {
    if (localSearchId || ownerKind === "track") return;
    const stored = readOwnerArtworkSearch(ownerKind, ownerId);
    if (!stored) return;
    const next = new URLSearchParams(searchParams);
    next.set("artworkSearch", stored);
    setSearchParams(next, { replace: true });
  }, [localSearchId, ownerKind, ownerId, searchParams, setSearchParams]);

  useEffect(() => {
    if (!localSearchId || terminal(searchStatus)) return;
    const handle = window.setInterval(() => search.reload(), 2_000);
    return () => window.clearInterval(handle);
  }, [localSearchId, searchStatus, search.reload]);

  useEffect(() => {
    if (localSearchId && terminal(searchStatus)) {
      inventory.reload();
      identity.reload();
      currentPrimary.reload();
    }
  }, [
    localSearchId,
    searchStatus,
    inventory.reload,
    identity.reload,
    currentPrimary.reload,
  ]);

  useEffect(() => {
    if (!gallerySearchId || terminal(galleryStatus)) return;
    const handle = window.setInterval(() => gallerySearch.reload(), 2_000);
    return () => window.clearInterval(handle);
  }, [gallerySearchId, galleryStatus, gallerySearch.reload]);

  useEffect(() => {
    if (gallerySearchId && terminal(galleryStatus)) {
      inventory.reload();
      identity.reload();
      currentPrimary.reload();
    }
  }, [
    gallerySearchId,
    galleryStatus,
    inventory.reload,
    identity.reload,
    currentPrimary.reload,
  ]);

  useEffect(() => {
    if (!alternativeRequestId || alternativeStatus !== "pending") return;
    const handle = window.setInterval(() => alternativeRequest.reload(), 2_000);
    return () => window.clearInterval(handle);
  }, [alternativeRequestId, alternativeStatus, alternativeRequest.reload]);

  const target = useMemo(
    () =>
      search.data?.targets.find(
        (item) => item.ownerId === ownerId && item.ownerKind === ownerKind,
      ),
    [search.data, ownerId, ownerKind],
  );

  const resolved = detail.data;
  const renderable = resolved && resolved.current && resolved.derivativeCount > 0;
  const key = resolved ? `${resolved.id}:${resolved.revision}` : null;

  useEffect(() => {
    if (!resolved || !renderable || !key) return;
    const size = resolved.derivatives.reduce(
      (best, derivative) => (derivative.width > best ? derivative.width : best),
      250,
    );
    let cancelled = false;
    getArtworkVariant(artworkVariantBase(resolved.id, resolved.revision), size)
      .then((blob) => toInlineImage(blob))
      .then((src) => {
        if (!cancelled) setImage({ key, src });
      })
      .catch((caught) => {
        if (cancelled || (caught instanceof ApiError && caught.kind === "aborted"))
          return;
        setErrorKey(key);
      });
    return () => {
      cancelled = true;
    };
  }, [resolved, renderable, key]);

  const purpose = ownerKind === "artist" ? "artist_portrait" : "front";
  const displayName =
    ownerKind === "artist"
      ? "Artist image"
      : ownerKind === "release"
        ? "cover"
        : "image";
  const history = (primaryHistory.data?.items ?? [])
    .filter(
      (item) =>
        ownerKind !== "track" &&
        item.role === "primary" &&
        item.current === false &&
        item.id !== current?.id &&
        item.ownerKind === ownerKind &&
        item.ownerId === ownerId,
    )
    .slice(0, 5);

  async function startSearch(mode: "fill" | "replace") {
    if (ownerKind === "track") return;
    setActionError(null);
    setSubmitting(true);
    searchIdempotencyKey.current ??= crypto.randomUUID();
    try {
      const batch = await submitArtworkSearch(
        {
          scope: "targets",
          ...(ownerKind === "artist" ? { artistId: ownerId } : {}),
          purpose,
          targets: [
            {
              ownerKind,
              ownerId,
              intent: mode === "fill" ? "fill" : "replace",
              ...(mode === "replace" && current
                ? {
                    expectedArtworkId: current.id,
                    expectedRevision: current.revision,
                    ...(reason ? { reason } : {}),
                  }
                : {}),
            },
          ],
        },
        searchIdempotencyKey.current ?? undefined,
      );
      searchIdempotencyKey.current = null;
      rememberOwnerArtworkSearch(ownerKind, ownerId, batch.id);
      const next = new URLSearchParams(searchParams);
      next.set("artworkSearch", batch.id);
      setSearchParams(next, { replace: true });
      search.reload();
    } catch (caught) {
      setActionError(
        caught instanceof ApiError
          ? caught
          : new ApiError({
              kind: "contract",
              status: 0,
              code: "unexpected_error",
              cause: caught,
            }),
      );
    } finally {
      setSubmitting(false);
    }
  }

  const galleryItems =
    ownerKind === "artist"
      ? items
          .filter(
            (item) =>
              item.current &&
              item.role === "additional" &&
              (item.purpose === "artist_portrait" || item.purpose === "artist_logo"),
          )
          .slice(0, 12)
      : [];

  async function submitGalleryReplacement() {
    const selected = Object.values(selectedGallery);
    if (selected.length === 0 || ownerKind !== "artist") return;
    setActionError(null);
    setGallerySubmitting(true);
    galleryIdempotencyKey.current ??= crypto.randomUUID();
    try {
      const batch = await submitArtworkSearch(
        {
          scope: "targets",
          artistId: ownerId,
          purpose: "artist_portrait",
          targets: selected.map((item) => ({
            ownerKind: "artist",
            ownerId,
            purpose: item.purpose,
            intent: "replace",
            expectedAdditionalArtworkId: item.id,
            expectedAdditionalRevision: item.revision,
            ...(galleryReason ? { reason: galleryReason } : {}),
          })),
        },
        galleryIdempotencyKey.current ?? undefined,
      );
      galleryIdempotencyKey.current = null;
      const next = new URLSearchParams(searchParams);
      next.set("artworkGallery", batch.id);
      setSearchParams(next, { replace: true });
      setGalleryConfirm(false);
      setSelectedGallery({});
      gallerySearch.reload();
    } catch (caught) {
      setActionError(
        caught instanceof ApiError
          ? caught
          : new ApiError({
              kind: "contract",
              status: 0,
              code: "unexpected_error",
              cause: caught,
            }),
      );
    } finally {
      setGallerySubmitting(false);
    }
  }

  async function cancelGallerySearch() {
    if (!gallerySearchId) return;
    setGallerySubmitting(true);
    try {
      await cancelArtworkSearch(gallerySearchId);
      gallerySearch.reload();
    } catch (caught) {
      setActionError(
        caught instanceof ApiError
          ? caught
          : new ApiError({
              kind: "contract",
              status: 0,
              code: "unexpected_error",
              cause: caught,
            }),
      );
    } finally {
      setGallerySubmitting(false);
    }
  }

  async function searchAlternatives() {
    if (ownerKind === "track") return;
    setAlternativeError(null);
    setAlternativeSubmitting(true);
    try {
      const request = await searchArtworkAlternatives({
        ownerKind,
        ownerId,
        purpose,
      });
      setAlternativeRequestId(request.requestId);
    } catch (caught) {
      setAlternativeError(
        caught instanceof ApiError
          ? caught
          : new ApiError({
              kind: "contract",
              status: 0,
              code: "unexpected_error",
              cause: caught,
            }),
      );
    } finally {
      setAlternativeSubmitting(false);
    }
  }

  async function chooseAlternative(candidate: ArtworkAlternative) {
    if (ownerKind === "track") return;
    setAlternativeError(null);
    setAlternativeSelecting(candidate.id);
    try {
      await selectArtworkAlternative(candidate.id, {
        intent: current ? "replace" : "fill",
        ...(current
          ? {
              expectedArtworkId: current.id,
              expectedRevision: current.revision,
              ...(reason ? { reason } : {}),
            }
          : {}),
      });
      setAlternativeRequestId(null);
      inventory.reload();
      currentPrimary.reload();
      identity.reload();
    } catch (caught) {
      setAlternativeError(
        caught instanceof ApiError
          ? caught
          : new ApiError({
              kind: "contract",
              status: 0,
              code: "unexpected_error",
              cause: caught,
            }),
      );
    } finally {
      setAlternativeSelecting(null);
    }
  }

  async function revokeExclusion(exclusionId: string) {
    if (ownerKind === "track") return;
    setActionError(null);
    setRevokingExclusionId(exclusionId);
    try {
      await revokeArtworkExclusion(ownerKind, ownerId, exclusionId);
      exclusions.reload();
    } catch (caught) {
      setActionError(
        caught instanceof ApiError
          ? caught
          : new ApiError({
              kind: "contract",
              status: 0,
              code: "unexpected_error",
              cause: caught,
            }),
      );
    } finally {
      setRevokingExclusionId(null);
    }
  }

  async function restore(item: OwnerArtwork) {
    if (!current) return;
    setActionError(null);
    setRestoringId(item.id);
    try {
      await restoreArtwork(ownerKind as "artist" | "release", ownerId, {
        artworkId: item.id,
        expectedArtworkId: current.id,
        expectedRevision: current.revision,
      });
      inventory.reload();
      currentPrimary.reload();
      identity.reload();
      detail.reload();
      exclusions.reload();
    } catch (caught) {
      setActionError(
        caught instanceof ApiError
          ? caught
          : new ApiError({
              kind: "contract",
              status: 0,
              code: "unexpected_error",
              cause: caught,
            }),
      );
    } finally {
      setRestoringId(null);
    }
  }

  const searchSummary = targetSummary(target || undefined);
  if (inventory.status === "error") {
    return <MutationError error={inventory.error} onReRead={inventory.reload} />;
  }
  if (!inventory.data) {
    return <div className="skeleton" style={{ width: "100%", aspectRatio: "1 / 1" }} />;
  }
  if (detail.status === "error") {
    return <MutationError error={detail.error} onReRead={detail.reload} />;
  }
  const imageBlock =
    renderable && image && image.key === key ? (
      <figure style={{ margin: 0 }}>
        <img
          src={image.src}
          alt={`Current artwork for ${ownerKind} ${ownerId}`}
          width={250}
          height={250}
          style={{
            width: "100%",
            maxWidth: 250,
            height: "auto",
            border: "1px solid var(--border)",
            borderRadius: 8,
          }}
        />
        <figcaption className="tiny subtle" style={{ marginTop: 4 }}>
          Revision {detail.data?.revision} · {detail.data?.purpose} ·{" "}
          {detail.data?.sourceKind} · {detail.data?.width}×{detail.data?.height}
          {detail.data?.provenance ? ` · ${detail.data.provenance.provider}` : ""}
        </figcaption>
      </figure>
    ) : renderable && key && errorKey === key ? (
      <div className="empty">
        The current artwork derivative could not be loaded. Use{" "}
        <NavLink to={`/library/artwork/${ownerKind}/${ownerId}`}>Artwork</NavLink> to
        re-upload.
      </div>
    ) : (
      <figure style={{ margin: 0 }} role="status">
        <img
          src={ownerArtworkUrl(ownerKind, ownerId)}
          alt=""
          aria-hidden="true"
          width={250}
          height={250}
          style={{
            width: "100%",
            maxWidth: 250,
            height: "auto",
            border: "1px solid var(--border)",
            borderRadius: 8,
          }}
        />
        <figcaption className="tiny subtle" style={{ marginTop: 4 }}>
          <IconPhoto size={14} aria-hidden /> No artwork is registered for this{" "}
          {ownerKind === "artist"
            ? "artist"
            : ownerKind === "release"
              ? "Release"
              : "Track"}
          . The default placeholder is shown. Upload one or let ingestion attach a
          detected cover.
        </figcaption>
      </figure>
    );

  return (
    <div className="stack-sm">
      {imageBlock}
      {ownerKind !== "track" ? (
        <div className="stack-sm" aria-label={`Artwork actions for ${ownerKind}`}>
          <div className="button-row">
            {current ? (
              <Button
                compact
                icon={<IconSearch size={14} aria-hidden />}
                pending={submitting}
                onClick={() => {
                  if (current.sourceKind === "upload") {
                    setManualReplaceConfirm(true);
                  } else {
                    void startSearch("replace");
                  }
                }}
              >
                Find replacement
              </Button>
            ) : (
              <Button
                compact
                variant="primary"
                icon={<IconSearch size={14} aria-hidden />}
                pending={submitting}
                onClick={() => startSearch("fill")}
              >
                {ownerKind === "artist" ? "Find Artist image" : "Find cover"}
              </Button>
            )}
            <NavLink
              className="btn compact"
              to={`/library/artwork/${ownerKind}/${ownerId}`}
            >
              Upload / URL
            </NavLink>
          </div>
          {current ? (
            <label className="field" htmlFor={`artwork-replacement-reason-${ownerId}`}>
              <span className="tiny subtle">Replacement reason (optional)</span>
              <select
                id={`artwork-replacement-reason-${ownerId}`}
                value={reason}
                onChange={(event) => setReason(event.target.value as ReplacementReason)}
              >
                {REASONS.map((option) => (
                  <option key={option.value} value={option.value}>
                    {option.label}
                  </option>
                ))}
              </select>
            </label>
          ) : null}
          {actionError ? <MutationError error={actionError} /> : null}
          {localSearchId ? (
            <div className="stack-sm" role="status" aria-live="polite">
              <p className="small">
                <strong>{displayName} search:</strong>{" "}
                {search.data?.status ?? "loading"}
                {search.data ? (
                  <>
                    {" "}
                    · missed {search.data.filled + search.data.replaced} · unchanged{" "}
                    {search.data.unchanged} · skipped {search.data.skipped} · needs
                    review {search.data.needsReview}
                  </>
                ) : null}
              </p>
              {searchSummary ? <p className="small">{searchSummary}</p> : null}
              {target?.outcomeDetail ? (
                <p className="small subtle">{target.outcomeDetail}</p>
              ) : null}
              {search.data && search.data.ownerCounts.length > 0 ? (
                <p className="tiny subtle">
                  {search.data.ownerCounts
                    .map(
                      (count) =>
                        `${count.ownerKind}: scanned ${count.scanned} · admitted ${count.admitted} · filled ${count.filled} · replaced ${count.replaced} · unchanged ${count.unchanged} · skipped ${count.skipped} · failed ${count.failed} · remaining ${count.remaining}`,
                    )
                    .join(" | ")}
                </p>
              ) : null}
              {search.data && search.data.providerCounts.length > 0 ? (
                <p className="tiny subtle">
                  {search.data.providerCounts
                    .map(
                      (count) =>
                        `${count.provider}: filled ${count.filled} · replaced ${count.replaced} · failed ${count.failed} · total ${count.total}`,
                    )
                    .join(" | ")}
                </p>
              ) : null}
              {search.status === "error" ? (
                <MutationError error={search.error} onReRead={search.reload} />
              ) : null}
              {terminal(searchStatus) ? (
                <div className="button-row">
                  {search.data && search.data.failed + search.data.skipped > 0 ? (
                    <Button
                      compact
                      pending={submitting}
                      icon={<IconRefresh size={14} aria-hidden />}
                      onClick={() => {
                        void startSearch(current ? "replace" : "fill");
                      }}
                    >
                      Retry search
                    </Button>
                  ) : null}
                  <Button
                    compact
                    icon={<IconRefresh size={14} aria-hidden />}
                    onClick={() => inventory.reload()}
                  >
                    Refresh artwork
                  </Button>
                  <Button
                    compact
                    variant="ghost"
                    onClick={() => {
                      forgetOwnerArtworkSearch(ownerKind, ownerId);
                      const next = new URLSearchParams(searchParams);
                      next.delete("artworkSearch");
                      setSearchParams(next, { replace: true });
                    }}
                  >
                    Dismiss status
                  </Button>
                </div>
              ) : null}
            </div>
          ) : null}
        </div>
      ) : null}
      {identity.data?.resolution ? (
        <details>
          <summary className="small">
            Identity evidence · {identity.data.resolution.status}
          </summary>
          <div className="stack-sm" style={{ marginTop: 6 }}>
            <p className="small">
              Provider {identity.data.resolution.provider} · expires{" "}
              {new Date(identity.data.resolution.expiresAtMillis).toLocaleString()}
            </p>
            <p className="small mono">
              {identity.data.resolution.artistMbid
                ? `artist ${identity.data.resolution.artistMbid} `
                : ""}
              {identity.data.resolution.releaseMbid
                ? `release ${identity.data.resolution.releaseMbid} `
                : ""}
              {identity.data.resolution.releaseGroupMbid
                ? `group ${identity.data.resolution.releaseGroupMbid} `
                : ""}
              {identity.data.resolution.wikidataQid
                ? `wikidata ${identity.data.resolution.wikidataQid}`
                : ""}
            </p>
            <p className="small">{identity.data.resolution.evidence}</p>
            <p className="tiny subtle">
              Proposed evidence only; accepted canonical identifiers are not changed.
            </p>
          </div>
        </details>
      ) : null}
      {ownerKind !== "track" ? (
        <section className="stack-sm" aria-label="Review-only artwork alternatives">
          <div className="button-row">
            <Button
              compact
              icon={<IconSearch size={14} aria-hidden />}
              pending={alternativeSearching}
              onClick={() => void searchAlternatives()}
            >
              Search for alternatives
            </Button>
          </div>
          <p className="form-note">
            Enabled providers in automatic or review-required mode may be queried within
            the shared budget. All candidates still require an explicit choice.
            Candidates are transient, require an explicit choice and are not published
            automatically. Verify the source and reuse rights before selecting an image.
          </p>
          {alternativeError ? <MutationError error={alternativeError} /> : null}
          {alternativeStatus === "pending" ? (
            <p className="small" role="status">
              Searching configured review providers in the worker…
            </p>
          ) : null}
          {alternatives.length > 0 ? (
            <div
              role="list"
              style={{ display: "flex", flexWrap: "wrap", gap: 12 }}
              aria-label="Review candidates"
            >
              {alternatives.map((candidate) => (
                <article
                  key={candidate.id}
                  role="listitem"
                  style={{
                    width: 170,
                    display: "flex",
                    flexDirection: "column",
                    gap: 4,
                  }}
                >
                  <img
                    src={candidate.previewUrl}
                    alt={`Review candidate from ${candidate.provider}`}
                    width={170}
                    height={170}
                    style={{
                      width: 170,
                      height: 170,
                      objectFit: "cover",
                      border: "1px solid var(--border)",
                      borderRadius: 8,
                    }}
                  />
                  <span className="tiny subtle">
                    {candidate.provider} · {candidate.width}×{candidate.height} ·{" "}
                    {candidate.confidence}
                  </span>
                  {candidate.attribution ? (
                    <span className="tiny subtle">{candidate.attribution}</span>
                  ) : null}
                  <span className="tiny subtle">{candidate.evidence}</span>
                  <Button
                    compact
                    variant="primary"
                    pending={alternativeSelecting === candidate.id}
                    onClick={() => void chooseAlternative(candidate)}
                  >
                    Use this image
                  </Button>
                </article>
              ))}
            </div>
          ) : null}
          {alternativeDiagnostics.length > 0 && alternatives.length === 0 ? (
            <p className="small" role="status">
              No review candidate was available: {alternativeDiagnostics.join(", ")}
            </p>
          ) : null}
          {alternativeStatus === "expired" || alternativeStatus === "failed" ? (
            <p className="small" role="status">
              The review request ended without usable candidates. Search again.
            </p>
          ) : null}
        </section>
      ) : null}
      {ownerKind === "artist" && galleryItems.length > 0 ? (
        <section className="stack-sm" aria-label="Additional Artist gallery">
          <h4 style={{ margin: 0 }}>Additional gallery images</h4>
          <p className="form-note">
            Select additional photos or logos by image id and revision. Primary artwork
            is not included in this selection and is never retired by a gallery
            replacement.
          </p>
          <div style={{ display: "flex", flexWrap: "wrap", gap: 10 }}>
            {galleryItems.map((item) => (
              <GalleryThumb
                key={`${item.id}:${item.revision}`}
                item={item}
                selected={Boolean(selectedGallery[item.id])}
                onToggle={() =>
                  setSelectedGallery((current) => {
                    const next = { ...current };
                    if (next[item.id]) delete next[item.id];
                    else
                      next[item.id] = {
                        id: item.id,
                        revision: item.revision,
                        purpose:
                          item.purpose === "artist_logo"
                            ? "artist_logo"
                            : "artist_portrait",
                      };
                    return next;
                  })
                }
              />
            ))}
          </div>
          <div className="button-row">
            <Button
              compact
              icon={<IconSearch size={14} aria-hidden />}
              disabled={
                Object.keys(selectedGallery).length === 0 ||
                gallerySubmitting ||
                (Boolean(gallerySearchId) && !terminal(galleryStatus))
              }
              onClick={() => setGalleryConfirm(true)}
            >
              Find replacements for selected ({Object.keys(selectedGallery).length})
            </Button>
          </div>
          {galleryConfirm ? (
            <div
              className="stack-sm"
              role="dialog"
              aria-label="Confirm gallery replacement"
            >
              <p className="small">
                Replace {Object.keys(selectedGallery).length} selected gallery image(s).
                The current images stay visible until a qualified replacement is ready;
                every unselected row and the Artist primary are preserved.
              </p>
              <label className="field" htmlFor={`gallery-reason-${ownerId}`}>
                <span className="small">Replacement reason (optional)</span>
                <select
                  id={`gallery-reason-${ownerId}`}
                  value={galleryReason}
                  onChange={(event) =>
                    setGalleryReason(event.target.value as ReplacementReason)
                  }
                >
                  {REASONS.map((option) => (
                    <option key={option.value} value={option.value}>
                      {option.label}
                    </option>
                  ))}
                </select>
              </label>
              <div className="button-row">
                <Button
                  variant="primary"
                  pending={gallerySubmitting}
                  onClick={() => void submitGalleryReplacement()}
                >
                  Confirm gallery replacement
                </Button>
                <Button variant="ghost" onClick={() => setGalleryConfirm(false)}>
                  Cancel
                </Button>
              </div>
            </div>
          ) : null}
          {gallerySearchId ? (
            <div className="stack-sm" role="status" aria-live="polite">
              <p className="small">
                <strong>Gallery replacement:</strong>{" "}
                {gallerySearch.data?.status ?? "loading"}
                {gallerySearch.data ? (
                  <>
                    {" "}
                    · processed {gallerySearch.data.processed}/
                    {gallerySearch.data.totalTargets} · replaced{" "}
                    {gallerySearch.data.replaced} · skipped {gallerySearch.data.skipped}{" "}
                    · needs review {gallerySearch.data.needsReview} · failed{" "}
                    {gallerySearch.data.failed}
                  </>
                ) : null}
              </p>
              {gallerySearch.status === "error" ? (
                <MutationError
                  error={gallerySearch.error}
                  onReRead={gallerySearch.reload}
                />
              ) : null}
              <div className="button-row">
                {galleryStatus === "pending" || galleryStatus === "running" ? (
                  <Button
                    compact
                    pending={gallerySubmitting}
                    onClick={() => void cancelGallerySearch()}
                  >
                    Cancel outstanding gallery work
                  </Button>
                ) : (
                  <Button
                    compact
                    variant="ghost"
                    onClick={() => {
                      const next = new URLSearchParams(searchParams);
                      next.delete("artworkGallery");
                      setSearchParams(next, { replace: true });
                    }}
                  >
                    Dismiss gallery result
                  </Button>
                )}
              </div>
            </div>
          ) : null}
        </section>
      ) : null}
      {ownerKind !== "track" &&
      (exclusions.data?.items ?? []).some((item) => item.revokedAtMillis === null) ? (
        <details>
          <summary className="small">Excluded images</summary>
          <ul className="stack-sm" style={{ listStyle: "none", padding: 0 }}>
            {(exclusions.data?.items ?? [])
              .filter((item) => item.revokedAtMillis === null)
              .map((item) => (
                <li key={item.id} className="small">
                  <div>
                    {item.reason.replaceAll("_", " ")} · {item.purpose}
                    {item.contentDigest ? ` · ${item.contentDigest.slice(0, 12)}…` : ""}
                  </div>
                  <Button
                    compact
                    pending={revokingExclusionId === item.id}
                    onClick={() => void revokeExclusion(item.id)}
                  >
                    Allow this image again
                  </Button>
                </li>
              ))}
          </ul>
        </details>
      ) : null}
      {history.length > 0 && current ? (
        <details>
          <summary className="small">Previous revisions ({history.length})</summary>
          <ul className="stack-sm" style={{ listStyle: "none", padding: 0 }}>
            {history.map((item) => (
              <li key={`${item.id}:${item.revision}`} className="small">
                <div>
                  Revision {item.revision} · {item.width}×{item.height} ·{" "}
                  {item.sourceKind}
                  {item.provenance ? ` · ${item.provenance.provider}` : ""}
                  {item.retiredAtMillis
                    ? ` · retired ${new Date(item.retiredAtMillis).toLocaleString()}`
                    : ""}
                </div>
                {item.provenance?.attribution || item.provenance?.decisionEvidence ? (
                  <div className="tiny subtle">
                    {item.provenance.attribution ?? ""}
                    {item.provenance.attribution && item.provenance.decisionEvidence
                      ? " · "
                      : ""}
                    {item.provenance.decisionEvidence ?? ""}
                  </div>
                ) : null}
                <Button
                  compact
                  icon={<IconRestore size={14} aria-hidden />}
                  pending={restoringId === item.id}
                  onClick={() => restore(item)}
                >
                  Restore this revision
                </Button>
              </li>
            ))}
          </ul>
        </details>
      ) : null}
      <ConfirmDialog
        opened={manualReplaceConfirm}
        title="Replace manually supplied artwork?"
        intro="This image was supplied manually. Finding a replacement will replace it once a qualified image is ready."
        consequence="The manual upload remains the current image until a replacement is published. Manual uploads and later edits still win."
        confirmLabel="Find replacement"
        pending={submitting}
        onCancel={() => setManualReplaceConfirm(false)}
        onConfirm={() => {
          setManualReplaceConfirm(false);
          void startSearch("replace");
        }}
      />
    </div>
  );
}
