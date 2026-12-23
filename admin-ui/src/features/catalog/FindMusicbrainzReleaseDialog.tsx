import { useEffect, useMemo, useState } from "react";
import { Modal, Radio, TextInput } from "@mantine/core";
import { IconCheck, IconPhoto, IconSearch } from "@tabler/icons-react";
import {
  linkReleaseMusicbrainz,
  listMusicbrainzArtistReleases,
} from "../../api/endpoints";
import type {
  MusicbrainzLinkReleaseResult,
  MusicbrainzRelease,
  ReleaseDetail,
} from "../../api/types";
import { ApiError } from "../../api/errors";
import { Button } from "../../design-system/Button";
import { Notice, StatusPill } from "../../design-system/layout";
import { MutationError } from "../../design-system/AsyncBoundary";
import { useMutation } from "../../shared/useMutation";
import { useToast } from "../../design-system/Toast";
import { formatCount } from "../../shared/format";

export type FindMusicbrainzReleaseDialogProps = {
  opened: boolean;
  release: ReleaseDetail;
  artistMbid: string;
  onClose: () => void;
  onSaved: (result: MusicbrainzLinkReleaseResult) => void;
};

function normalizeFilterText(value: string): string {
  return value
    .replace(/[\u2018\u2019\u201A\u201B\u2032`]/g, "'")
    .replace(/[\u201C\u201D\u201E\u201F\u2033]/g, '"')
    .replace(/[\u2010-\u2015]/g, "-")
    .trim()
    .toLowerCase();
}

export function FindMusicbrainzReleaseDialog({
  opened,
  release,
  artistMbid,
  onClose,
  onSaved,
}: FindMusicbrainzReleaseDialogProps) {
  const [filter, setFilter] = useState(release.title);
  const [releases, setReleases] = useState<MusicbrainzRelease[]>([]);
  const [selectedMbid, setSelectedMbid] = useState<string | null>(
    release.musicbrainzReleaseId ?? null,
  );
  const [loading, setLoading] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [loaded, setLoaded] = useState(false);
  const { notify } = useToast();

  const saveMutation = useMutation(
    (input: { releaseMbid: string; releaseGroupMbid: string }) =>
      linkReleaseMusicbrainz(release.id, {
        revision: release.revision,
        releaseMbid: input.releaseMbid,
        releaseGroupMbid: input.releaseGroupMbid,
      }),
  );

  useEffect(() => {
    if (!opened || !artistMbid) return undefined;
    const controller = new AbortController();
    let cancelled = false;
    void listMusicbrainzArtistReleases(artistMbid, 2000, controller.signal)
      .then((response) => {
        if (cancelled) return;
        setReleases(response.items);
        setLoadError(null);
        setLoaded(true);
        setSelectedMbid((current) => {
          if (current && response.items.some((item) => item.releaseMbid === current)) {
            return current;
          }
          const lowerTitle = normalizeFilterText(release.title);
          const titleMatch = response.items.find(
            (item) => normalizeFilterText(item.title) === lowerTitle,
          );
          return titleMatch ? titleMatch.releaseMbid : null;
        });
      })
      .catch((error: unknown) => {
        if (cancelled || controller.signal.aborted) return;
        setLoadError(
          error instanceof ApiError
            ? error.message
            : "Could not load releases from the local MusicBrainz database.",
        );
        setReleases([]);
        setLoaded(true);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
      controller.abort();
    };
  }, [opened, artistMbid, release.title]);

  const filtered = useMemo(() => {
    const q = normalizeFilterText(filter);
    if (!q) return releases;
    return releases.filter((item) => {
      const yearStr = item.year ? String(item.year) : "";
      const typeStr = item.primaryType ?? "";
      return (
        normalizeFilterText(item.title).includes(q) ||
        yearStr.includes(q) ||
        typeStr.toLowerCase().includes(q) ||
        item.releaseMbid.toLowerCase().includes(q)
      );
    });
  }, [releases, filter]);

  const selectedMatch =
    releases.find((item) => item.releaseMbid === selectedMbid) ?? null;

  return (
    <Modal opened={opened} onClose={onClose} title="Find MusicBrainz Release" size="lg">
      <div className="stack-sm">
        <p className="muted small">
          Select the matching MusicBrainz release for <strong>{release.title}</strong>{" "}
          by <strong>{release.mainArtist.name}</strong>. Saving updates the MusicBrainz
          Release and Release Group IDs, fills any missing metadata, and fetches the
          cover from Cover Art Archive if this release has none.
        </p>

        <TextInput
          aria-label="Filter MusicBrainz releases"
          leftSection={<IconSearch size={15} />}
          value={filter}
          onChange={(event) => setFilter(event.currentTarget.value)}
          placeholder="Filter releases by title, year, or type..."
          disabled={saveMutation.pending}
        />

        {loadError ? (
          <Notice tone="warning" title="MusicBrainz lookup unavailable">
            {loadError}
          </Notice>
        ) : null}

        {!loaded && !loadError ? (
          <p className="muted small">
            {loading ? "Loading releases..." : "Loading MusicBrainz releases..."}
          </p>
        ) : null}

        {loaded && !loadError && filtered.length === 0 ? (
          <Notice tone="info" title="No matching releases">
            {releases.length === 0 ? (
              "No releases were found for this Artist's MusicBrainz ID in the local mirror."
            ) : (
              <div className="row-between" style={{ gap: 8, flexWrap: "wrap" }}>
                <span>No releases matched &ldquo;{filter.trim()}&rdquo;.</span>
                <Button compact onClick={() => setFilter("")}>
                  Show all ({releases.length})
                </Button>
              </div>
            )}
          </Notice>
        ) : null}

        {filtered.length > 0 ? (
          <Radio.Group
            value={selectedMbid ?? ""}
            onChange={(value) => setSelectedMbid(value || null)}
            aria-label="MusicBrainz releases"
          >
            <div
              className="stack-sm"
              style={{ maxHeight: "380px", overflowY: "auto", paddingRight: "4px" }}
            >
              {filtered.map((item) => {
                const isSelected = selectedMbid === item.releaseMbid;
                return (
                  <div
                    key={item.releaseMbid}
                    role="button"
                    tabIndex={0}
                    onClick={() => setSelectedMbid(item.releaseMbid)}
                    onKeyDown={(event) => {
                      if (event.key === "Enter" || event.key === " ") {
                        event.preventDefault();
                        setSelectedMbid(item.releaseMbid);
                      }
                    }}
                    style={{
                      display: "flex",
                      alignItems: "flex-start",
                      gap: "12px",
                      padding: "10px 12px",
                      borderRadius: "8px",
                      border: isSelected
                        ? "1px solid var(--mantine-color-violet-5)"
                        : "1px solid var(--border, rgba(255,255,255,0.12))",
                      background: isSelected
                        ? "rgba(124, 92, 255, 0.10)"
                        : "transparent",
                      cursor: "pointer",
                    }}
                  >
                    <Radio value={item.releaseMbid} aria-label={item.title} mt={2} />
                    <div style={{ flex: 1, minWidth: 0 }}>
                      <div className="row-between" style={{ gap: "8px" }}>
                        <strong>{item.title}</strong>
                        <div className="button-row" style={{ gap: "6px" }}>
                          {item.hasCover ? (
                            <StatusPill tone="success" label="Cover" />
                          ) : null}
                          <span className="muted small">
                            {item.year ?? "—"}
                            {item.primaryType ? ` · ${item.primaryType}` : ""} ·{" "}
                            {formatCount(item.trackCount)} tracks
                          </span>
                        </div>
                      </div>
                      <div className="muted tiny" style={{ marginTop: "2px" }}>
                        Release:{" "}
                        <a
                          className="mono"
                          href={`https://musicbrainz.org/release/${item.releaseMbid}`}
                          target="_blank"
                          rel="noreferrer"
                          onClick={(event) => event.stopPropagation()}
                        >
                          {item.releaseMbid}
                        </a>
                        {item.releaseGroupMbid ? (
                          <>
                            {" "}
                            · Group:{" "}
                            <span className="mono">{item.releaseGroupMbid}</span>
                          </>
                        ) : null}
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>
          </Radio.Group>
        ) : null}

        {saveMutation.error ? <MutationError error={saveMutation.error} /> : null}

        <div className="button-row" style={{ justifyContent: "flex-end" }}>
          <Button variant="secondary" onClick={onClose} disabled={saveMutation.pending}>
            Cancel
          </Button>
          <Button
            variant="primary"
            icon={
              saveMutation.pending ? <IconPhoto size={15} /> : <IconCheck size={15} />
            }
            pending={saveMutation.pending}
            disabled={!selectedMatch}
            onClick={async () => {
              if (!selectedMatch) return;
              const result = await saveMutation.run({
                releaseMbid: selectedMatch.releaseMbid,
                releaseGroupMbid: selectedMatch.releaseGroupMbid,
              });
              if (result) {
                const details: string[] = [];
                if (result.updatedFields.length > 0) {
                  details.push(`filled ${result.updatedFields.join(", ")}`);
                }
                if (result.updatedTracks > 0) {
                  details.push(`${result.updatedTracks} track title(s)`);
                }
                if (result.coverFetched) {
                  details.push("cover fetched from Cover Art Archive");
                } else if (result.coverMessage) {
                  details.push(result.coverMessage);
                }
                notify({
                  tone: "success",
                  title: "MusicBrainz release saved",
                  message:
                    details.length > 0
                      ? details.join(" · ")
                      : `${selectedMatch.title} (${selectedMatch.releaseMbid})`,
                });
                onSaved(result);
                onClose();
              }
            }}
          >
            Save Selected
          </Button>
        </div>
      </div>
    </Modal>
  );
}
