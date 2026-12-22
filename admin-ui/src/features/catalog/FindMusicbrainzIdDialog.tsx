import { useEffect, useState } from "react";
import { Modal, Radio, TextInput } from "@mantine/core";
import { IconCheck, IconSearch } from "@tabler/icons-react";
import { searchMusicbrainzArtists, updateArtist } from "../../api/endpoints";
import type { ArtistDetail, MusicbrainzArtist } from "../../api/types";
import { Button } from "../../design-system/Button";
import { Notice } from "../../design-system/layout";
import { MutationError } from "../../design-system/AsyncBoundary";
import { useMutation } from "../../shared/useMutation";
import { useToast } from "../../design-system/Toast";
import { ApiError } from "../../api/errors";
import { formatCount } from "../../shared/format";

export type FindMusicbrainzIdDialogProps = {
  opened: boolean;
  artist: ArtistDetail;
  onClose: () => void;
  onSaved: () => void;
};

export function FindMusicbrainzIdDialog({
  opened,
  artist,
  onClose,
  onSaved,
}: FindMusicbrainzIdDialogProps) {
  const [query, setQuery] = useState(artist.name);
  const [results, setResults] = useState<MusicbrainzArtist[]>([]);
  const [selectedMbid, setSelectedMbid] = useState<string | null>(
    artist.musicbrainzId ?? null,
  );
  const [searching, setSearching] = useState(false);
  const [searchError, setSearchError] = useState<string | null>(null);
  const [hasSearched, setHasSearched] = useState(false);
  const { notify } = useToast();

  const saveMutation = useMutation(
    (input: { musicbrainzId: string; wikidataId?: string }) =>
      updateArtist(artist.id, {
        revision: artist.revision,
        musicbrainzId: input.musicbrainzId,
        ...(input.wikidataId ? { wikidataId: input.wikidataId } : {}),
      }),
  );

  const runSearch = async (term: string, signal?: AbortSignal) => {
    const trimmed = term.trim();
    if (!trimmed) {
      setResults([]);
      setSearchError(null);
      setHasSearched(true);
      return;
    }
    setSearching(true);
    setSearchError(null);
    try {
      const response = await searchMusicbrainzArtists(trimmed, 25, signal);
      setResults(response.items);
      setHasSearched(true);
      setSelectedMbid((current) => {
        if (current && response.items.some((item) => item.mbid === current)) {
          return current;
        }
        return response.items.length === 1 ? response.items[0]!.mbid : null;
      });
    } catch (error) {
      if (signal?.aborted) return;
      if (error instanceof ApiError) {
        setSearchError(error.message);
      } else {
        setSearchError("Could not search the local MusicBrainz database.");
      }
      setResults([]);
      setHasSearched(true);
    } finally {
      if (!signal?.aborted) {
        setSearching(false);
      }
    }
  };

  useEffect(() => {
    if (!opened) return undefined;
    const controller = new AbortController();
    let cancelled = false;
    const initialTerm = artist.name.trim();
    if (!initialTerm) return undefined;
    void searchMusicbrainzArtists(initialTerm, 25, controller.signal)
      .then((response) => {
        if (cancelled) return;
        setResults(response.items);
        setSearchError(null);
        setHasSearched(true);
        setSelectedMbid((current) => {
          if (current && response.items.some((item) => item.mbid === current)) {
            return current;
          }
          return response.items.length === 1 ? response.items[0]!.mbid : null;
        });
      })
      .catch((error: unknown) => {
        if (cancelled || controller.signal.aborted) return;
        setSearchError(
          error instanceof ApiError
            ? error.message
            : "Could not search the local MusicBrainz database.",
        );
        setResults([]);
        setHasSearched(true);
      });
    return () => {
      cancelled = true;
      controller.abort();
    };
  }, [opened, artist.name]);

  const selectedMatch = results.find((item) => item.mbid === selectedMbid) ?? null;

  return (
    <Modal opened={opened} onClose={onClose} title="Find MusicBrainz ID" size="lg">
      <div className="stack-sm">
        <p className="muted small">
          Search the local MusicBrainz database for <strong>{artist.name}</strong>, edit
          the search term if needed, select the matching artist, and save its
          MusicBrainz ID.
        </p>

        <form
          className="button-row"
          onSubmit={(event) => {
            event.preventDefault();
            void runSearch(query);
          }}
        >
          <TextInput
            aria-label="MusicBrainz artist search"
            value={query}
            onChange={(event) => setQuery(event.currentTarget.value)}
            placeholder="Artist name"
            style={{ flex: 1 }}
            disabled={searching || saveMutation.pending}
          />
          <Button
            type="submit"
            variant="secondary"
            icon={<IconSearch size={15} />}
            pending={searching}
            disabled={saveMutation.pending}
          >
            Search
          </Button>
        </form>

        {searchError ? (
          <Notice tone="warning" title="Search unavailable">
            {searchError}
          </Notice>
        ) : null}

        {!searching && hasSearched && !searchError && results.length === 0 ? (
          <Notice tone="info" title="No matches found">
            No MusicBrainz artists matched &ldquo;{query.trim()}&rdquo;. Try shortening
            or adjusting the search name.
          </Notice>
        ) : null}

        {results.length > 0 ? (
          <Radio.Group
            value={selectedMbid ?? ""}
            onChange={(value) => setSelectedMbid(value || null)}
            aria-label="MusicBrainz artist matches"
          >
            <div
              className="stack-sm"
              style={{ maxHeight: "360px", overflowY: "auto", paddingRight: "4px" }}
            >
              {results.map((item) => {
                const isSelected = selectedMbid === item.mbid;
                return (
                  <div
                    key={item.mbid}
                    role="button"
                    tabIndex={0}
                    onClick={() => setSelectedMbid(item.mbid)}
                    onKeyDown={(event) => {
                      if (event.key === "Enter" || event.key === " ") {
                        event.preventDefault();
                        setSelectedMbid(item.mbid);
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
                    <Radio value={item.mbid} aria-label={item.name} mt={2} />
                    <div style={{ flex: 1, minWidth: 0 }}>
                      <div className="row-between" style={{ gap: "8px" }}>
                        <strong>
                          {item.name}
                          {item.disambiguation ? (
                            <span className="muted" style={{ fontWeight: 400 }}>
                              {" "}
                              ({item.disambiguation})
                            </span>
                          ) : null}
                        </strong>
                        <span className="muted small">
                          {formatCount(item.releaseGroupCount)} release groups
                        </span>
                      </div>
                      <div className="muted tiny" style={{ marginTop: "2px" }}>
                        Sort: {item.sortName} ·{" "}
                        <a
                          className="mono"
                          href={`https://musicbrainz.org/artist/${item.mbid}`}
                          target="_blank"
                          rel="noreferrer"
                          onClick={(event) => event.stopPropagation()}
                        >
                          {item.mbid}
                        </a>
                        {item.wikidataId ? (
                          <>
                            {" "}
                            · Wikidata <span className="mono">{item.wikidataId}</span>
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
            icon={<IconCheck size={15} />}
            pending={saveMutation.pending}
            disabled={!selectedMatch}
            onClick={async () => {
              if (!selectedMatch) return;
              const result = await saveMutation.run({
                musicbrainzId: selectedMatch.mbid,
                wikidataId:
                  !artist.wikidataId && selectedMatch.wikidataId
                    ? selectedMatch.wikidataId
                    : undefined,
              });
              if (result) {
                notify({
                  tone: "success",
                  title: "MusicBrainz ID saved",
                  message: `${selectedMatch.name} (${selectedMatch.mbid})`,
                });
                onSaved();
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
