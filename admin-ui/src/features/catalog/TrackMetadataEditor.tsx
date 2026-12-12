import { useEffect, useState } from "react";
import { Checkbox, MultiSelect, Select, TextInput } from "@mantine/core";
import { IconDeviceFloppy, IconMusic, IconRefresh, IconTag } from "@tabler/icons-react";
import {
  getTrackTags,
  listGenres,
  searchCatalog,
  updateTrack,
  writeTrackTags,
  type TrackEditInput,
} from "../../api/endpoints";
import type { TrackDetail } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useToast } from "../../design-system/Toast";
import { KeyValueList, Notice, Panel, StatusPill } from "../../design-system/layout";
import { AsyncBoundary, MutationError } from "../../design-system/AsyncBoundary";
import { Button } from "../../design-system/Button";

type Membership = NonNullable<TrackDetail["memberships"]>[number];

function selectedMembership(
  memberships: Membership[],
  membershipId: string | null,
): Membership | null {
  if (memberships.length === 0) return null;
  return (
    memberships.find((membership) => membership.id === membershipId) ??
    memberships[0] ??
    null
  );
}

function ArtistPicker({
  id,
  value,
  currentLabel,
  label,
  disabled,
  onChange,
}: {
  id: string;
  value: string;
  currentLabel?: string;
  label: string;
  disabled?: boolean;
  onChange: (value: string, label?: string) => void;
}) {
  const [query, setQuery] = useState("");
  const [options, setOptions] = useState<Array<{ value: string; label: string }>>([]);

  useEffect(() => {
    const search = query.trim();
    if (search.length < 2) return;
    const controller = new AbortController();
    const timer = window.setTimeout(() => {
      searchCatalog(search, 20, controller.signal)
        .then((result) => {
          setOptions(
            result.artists.map((artist) => ({
              value: artist.id,
              label: artist.name,
            })),
          );
        })
        .catch(() => {
          setOptions([]);
        });
    }, 250);
    return () => {
      window.clearTimeout(timer);
      controller.abort();
    };
  }, [query]);

  const visibleOptions = query.trim().length < 2 ? [] : options;
  const data = value
    ? [
        { value, label: currentLabel ?? value },
        ...visibleOptions.filter((option) => option.value !== value),
      ]
    : visibleOptions;

  return (
    <Select
      id={id}
      label={label}
      data={data}
      value={value || null}
      onChange={(next) => {
        const selected = next ?? "";
        onChange(selected, data.find((option) => option.value === selected)?.label);
      }}
      onSearchChange={(next) => setQuery(next)}
      searchable
      clearable={false}
      allowDeselect={false}
      placeholder="Search Artists"
      nothingFoundMessage={
        query.trim().length < 2 ? "Type at least two characters" : "No matching Artist"
      }
      maxDropdownHeight={260}
      disabled={disabled}
    />
  );
}

type CoreDraft = {
  title: string;
  sortTitle: string;
  comment: string;
  bpm: string;
  membershipId: string;
  discNumber: string;
  position: string;
  displayTitle: string;
  isAddition: boolean;
  releaseTitle: string;
  releaseYear: string;
  releaseMainArtistId: string;
  releaseMainArtistName: string;
  writeTags: boolean;
};

function draftFrom(track: TrackDetail, membership: Membership | null): CoreDraft {
  return {
    title: track.title,
    sortTitle: track.sortTitle ?? "",
    comment: track.comment ?? "",
    bpm: track.bpm === undefined || track.bpm === null ? "" : String(track.bpm),
    membershipId: membership?.id ?? "",
    discNumber: membership ? String(membership.discNumber) : "",
    position: membership ? String(membership.position) : "",
    displayTitle: membership?.displayTitle ?? "",
    isAddition: membership?.isAddition ?? false,
    releaseTitle: membership?.releaseTitle ?? "",
    releaseYear: membership ? String(membership.releaseYear) : "",
    releaseMainArtistId: membership?.releaseMainArtistId ?? "",
    releaseMainArtistName: membership?.releaseMainArtistName ?? "",
    writeTags: true,
  };
}

function changedFields(
  draft: CoreDraft,
  membership: Membership | null,
): {
  membership?: NonNullable<TrackEditInput["membership"]>;
  release?: NonNullable<TrackEditInput["release"]>;
} {
  if (!membership) return {};
  const membershipChanged =
    draft.discNumber !== String(membership.discNumber) ||
    draft.position !== String(membership.position) ||
    draft.displayTitle.trim() !== (membership.displayTitle ?? "") ||
    draft.isAddition !== membership.isAddition;
  const releaseTitleChanged = draft.releaseTitle.trim() !== membership.releaseTitle;
  const releaseYearChanged =
    draft.releaseYear.trim() !== String(membership.releaseYear);
  const releaseArtistChanged =
    draft.releaseMainArtistId.trim() !== membership.releaseMainArtistId;
  const releaseChanged =
    releaseTitleChanged || releaseYearChanged || releaseArtistChanged;

  return {
    membership: membershipChanged
      ? {
          id: membership.id,
          discNumber: Number(draft.discNumber),
          position: Number(draft.position),
          displayTitle: draft.displayTitle.trim(),
          isAddition: draft.isAddition,
        }
      : undefined,
    release: releaseChanged
      ? {
          id: membership.releaseId,
          revision: membership.releaseRevision,
          ...(releaseTitleChanged ? { title: draft.releaseTitle.trim() } : {}),
          ...(releaseYearChanged ? { originalYear: Number(draft.releaseYear) } : {}),
          ...(releaseArtistChanged
            ? { mainArtistId: draft.releaseMainArtistId.trim() }
            : {}),
        }
      : undefined,
  };
}

export function TrackMetadataEditor({
  track,
  disabledReason,
  onSaved,
}: {
  track: TrackDetail;
  disabledReason?: string;
  onSaved: () => void;
}) {
  const memberships = track.memberships ?? [];
  const [membershipId, setMembershipId] = useState<string | null>(
    memberships[0]?.id ?? null,
  );
  const membership = selectedMembership(memberships, membershipId);
  const [draft, setDraft] = useState<CoreDraft>(() => draftFrom(track, membership));
  const mutation = useMutation(async (input: CoreDraft) => {
    const current = selectedMembership(memberships, input.membershipId);
    const changes = changedFields(input, current);
    const bpmText = input.bpm.trim();
    const bpm = bpmText === "" ? null : Number(bpmText);
    if (bpm !== null && (!Number.isInteger(bpm) || bpm < 1 || bpm > 1000)) {
      throw new Error("BPM must be a whole number between 1 and 1000");
    }
    const result = await updateTrack(track.id, {
      revision: track.revision ?? 0,
      title: input.title.trim(),
      sortTitle: input.sortTitle.trim(),
      comment: input.comment.trim(),
      bpm,
      ...changes,
    });
    let tagWarning: string | null = null;
    if (input.writeTags && current) {
      try {
        await writeTrackTags(track.id, {
          revision: result.revision,
          membershipId: current.id,
        });
      } catch {
        tagWarning =
          "The metadata was saved, but writing tags to the preferred media failed. Re-read and retry from the Media tags panel.";
      }
    }
    return { revision: result.revision, tagWarning };
  });
  const { notify } = useToast();

  const switchMembership = (next: string | null) => {
    setMembershipId(next);
    setDraft((current) => ({
      ...current,
      ...draftFrom(track, selectedMembership(memberships, next)),
      title: current.title,
      sortTitle: current.sortTitle,
      comment: current.comment,
      bpm: current.bpm,
      writeTags: current.writeTags,
    }));
  };

  const reset = () => {
    setMembershipId(memberships[0]?.id ?? null);
    setDraft(draftFrom(track, memberships[0] ?? null));
    mutation.reset();
  };

  const placementInvalid =
    membership !== null &&
    (draft.discNumber.trim() === "" ||
      draft.position.trim() === "" ||
      draft.releaseYear.trim() === "" ||
      draft.releaseTitle.trim() === "");

  return (
    <div className="stack-sm">
      {disabledReason ? (
        <Notice tone="warning" title="Editing is not available">
          {disabledReason}
        </Notice>
      ) : null}

      <div className="form-grid">
        <div className="field">
          <label htmlFor="track-edit-title">
            Title <span className="field-required">*</span>
          </label>
          <TextInput
            id="track-edit-title"
            value={draft.title}
            maxLength={1000}
            onChange={(event) =>
              setDraft({ ...draft, title: event.currentTarget.value })
            }
            disabled={Boolean(disabledReason) || mutation.pending}
          />
        </div>
        <div className="field">
          <label htmlFor="track-edit-sort-title">Sort title</label>
          <TextInput
            id="track-edit-sort-title"
            value={draft.sortTitle}
            maxLength={1000}
            onChange={(event) =>
              setDraft({ ...draft, sortTitle: event.currentTarget.value })
            }
            disabled={Boolean(disabledReason) || mutation.pending}
          />
          <small>Optional; written as the ID3 sort title and cleared when empty.</small>
        </div>
        <div className="field">
          <label htmlFor="track-edit-bpm">BPM</label>
          <TextInput
            id="track-edit-bpm"
            value={draft.bpm}
            inputMode="numeric"
            onChange={(event) => setDraft({ ...draft, bpm: event.currentTarget.value })}
            disabled={Boolean(disabledReason) || mutation.pending}
          />
          <small>Optional whole number, 1–1000.</small>
        </div>
        <div className="field">
          <label htmlFor="track-edit-comment">Comment</label>
          <TextInput
            id="track-edit-comment"
            value={draft.comment}
            maxLength={4000}
            onChange={(event) =>
              setDraft({ ...draft, comment: event.currentTarget.value })
            }
            disabled={Boolean(disabledReason) || mutation.pending}
          />
          <small>Optional editorial comment written to the media tag.</small>
        </div>
      </div>

      {memberships.length > 1 ? (
        <div className="field">
          <label htmlFor="track-edit-membership">Tag context membership</label>
          <Select
            id="track-edit-membership"
            data={memberships.map((item) => ({
              value: item.id,
              label: `${item.releaseTitle} · disc ${item.discNumber} · ${item.position}`,
            }))}
            value={membershipId}
            onChange={switchMembership}
            allowDeselect={false}
            disabled={Boolean(disabledReason) || mutation.pending}
          />
          <small>
            Track and disc number, album and year tags come from the selected Release
            membership.
          </small>
        </div>
      ) : null}

      {membership ? (
        <>
          <h3 className="section-title">Release context</h3>
          <Notice tone="info" title="Release-wide edit">
            Album, year and main Artist belong to the Release. Changing them here
            updates every Track on <strong>{membership.releaseTitle}</strong>.
          </Notice>
          <div className="form-grid">
            <div className="field">
              <label htmlFor="track-edit-release-title">Album</label>
              <TextInput
                id="track-edit-release-title"
                value={draft.releaseTitle}
                maxLength={1000}
                onChange={(event) =>
                  setDraft({ ...draft, releaseTitle: event.currentTarget.value })
                }
                disabled={Boolean(disabledReason) || mutation.pending}
              />
            </div>
            <div className="field">
              <label htmlFor="track-edit-release-year">Year</label>
              <TextInput
                id="track-edit-release-year"
                value={draft.releaseYear}
                inputMode="numeric"
                onChange={(event) =>
                  setDraft({ ...draft, releaseYear: event.currentTarget.value })
                }
                disabled={Boolean(disabledReason) || mutation.pending}
              />
              <small>Canonical original year, 1877–2200.</small>
            </div>
            <div className="field">
              <label htmlFor="track-edit-release-artist">Album artist</label>
              <ArtistPicker
                id="track-edit-release-artist"
                label="Album artist"
                value={draft.releaseMainArtistId}
                currentLabel={draft.releaseMainArtistName}
                onChange={(value, label) =>
                  setDraft({
                    ...draft,
                    releaseMainArtistId: value,
                    releaseMainArtistName: label ?? value,
                  })
                }
                disabled={Boolean(disabledReason) || mutation.pending}
              />
            </div>
          </div>

          <h3 className="section-title">Release placement</h3>
          <div className="form-grid">
            <div className="field">
              <label htmlFor="track-edit-disc">Disc number</label>
              <TextInput
                id="track-edit-disc"
                value={draft.discNumber}
                inputMode="numeric"
                onChange={(event) =>
                  setDraft({ ...draft, discNumber: event.currentTarget.value })
                }
                disabled={Boolean(disabledReason) || mutation.pending}
              />
            </div>
            <div className="field">
              <label htmlFor="track-edit-position">Track number</label>
              <TextInput
                id="track-edit-position"
                value={draft.position}
                inputMode="numeric"
                onChange={(event) =>
                  setDraft({ ...draft, position: event.currentTarget.value })
                }
                disabled={Boolean(disabledReason) || mutation.pending}
              />
            </div>
            <div className="field">
              <label htmlFor="track-edit-display-title">Display title</label>
              <TextInput
                id="track-edit-display-title"
                value={draft.displayTitle}
                maxLength={1000}
                onChange={(event) =>
                  setDraft({ ...draft, displayTitle: event.currentTarget.value })
                }
                disabled={Boolean(disabledReason) || mutation.pending}
              />
              <small>Contextual only; empty clears the override.</small>
            </div>
            <div className="field">
              <label>Accepted addition</label>
              <Checkbox
                checked={draft.isAddition}
                onChange={(event) =>
                  setDraft({
                    ...draft,
                    isAddition: event.currentTarget.checked,
                  })
                }
                label="This membership is an accepted addition"
                disabled={Boolean(disabledReason) || mutation.pending}
              />
            </div>
          </div>
        </>
      ) : (
        <Notice tone="info" title="No Release membership">
          This Track has no Release membership. Title, sort title, comment and BPM are
          still editable; album and year tags stay unset.
        </Notice>
      )}

      <div className="field">
        <Checkbox
          checked={draft.writeTags}
          onChange={(event) =>
            setDraft({ ...draft, writeTags: event.currentTarget.checked })
          }
          label="Write updated ID3 tags to the preferred media file after saving"
          description="Publishes a new immutable media asset revision; the previous asset is retained."
          disabled={Boolean(disabledReason) || mutation.pending}
        />
      </div>

      {mutation.error ? (
        <MutationError error={mutation.error} onReRead={onSaved} />
      ) : null}

      <div className="button-row">
        <Button
          variant="primary"
          icon={<IconDeviceFloppy size={15} />}
          pending={mutation.pending}
          disabled={
            Boolean(disabledReason) ||
            draft.title.trim().length === 0 ||
            placementInvalid ||
            (draft.bpm.trim() !== "" &&
              (!Number.isInteger(Number(draft.bpm)) ||
                Number(draft.bpm) < 1 ||
                Number(draft.bpm) > 1000))
          }
          onClick={async () => {
            const result = await mutation.run(draft);
            if (result) {
              notify({
                tone: result.tagWarning ? "warning" : "success",
                title: result.tagWarning
                  ? "Metadata saved; tag write failed"
                  : "Track saved",
                message: result.tagWarning ?? `Server revision ${result.revision}.`,
              });
              onSaved();
            }
          }}
        >
          Save track metadata
        </Button>
        <Button
          icon={<IconRefresh size={15} />}
          onClick={reset}
          disabled={mutation.pending}
        >
          Reset draft
        </Button>
        <span className="form-note">
          Conditional on Track revision {track.revision}. A stale revision or an active
          lock is reported as a conflict; nothing is overwritten.
        </span>
      </div>
    </div>
  );
}

export function TrackTagPanel({
  trackId,
  memberships,
  revision,
  disabledReason,
  onWritten,
}: {
  trackId: string;
  memberships: Membership[];
  revision: number;
  disabledReason?: string;
  onWritten: () => void;
}) {
  const [membershipId, setMembershipId] = useState<string | undefined>(
    memberships[0]?.id,
  );
  const tags = useApiResource(
    (signal) => getTrackTags(trackId, membershipId, signal),
    `track-tags:${trackId}:${membershipId ?? "default"}:${revision}`,
  );
  const mutation = useMutation(() =>
    writeTrackTags(trackId, { revision, membershipId }),
  );
  const { notify } = useToast();
  const projection = tags.data?.tags;
  return (
    <Panel
      title="Media tags (ID3)"
      icon={<IconTag size={17} />}
      actions={
        <Button
          icon={<IconRefresh size={15} />}
          compact
          onClick={tags.reload}
          pending={tags.refreshing}
        >
          Refresh
        </Button>
      }
    >
      <div className="stack-sm">
        {disabledReason ? (
          <Notice tone="warning" title="Tag writing is not available">
            {disabledReason}
          </Notice>
        ) : null}
        {memberships.length > 1 ? (
          <Select
            label="Tag context membership"
            data={memberships.map((item) => ({
              value: item.id,
              label: `${item.releaseTitle} · disc ${item.discNumber} · ${item.position}`,
            }))}
            value={membershipId ?? null}
            onChange={(value) => setMembershipId(value ?? undefined)}
            allowDeselect={false}
            disabled={Boolean(disabledReason)}
          />
        ) : null}
        <AsyncBoundary
          status={tags.status}
          error={tags.error}
          data={tags.data}
          onRetry={tags.reload}
          forbiddenCapability="admin_catalog"
          stale={tags.stale}
          updatedAt={tags.updatedAt}
        >
          {projection ? (
            <>
              <KeyValueList
                items={[
                  { term: "Title", value: projection.title ?? "—" },
                  { term: "Sort title", value: projection.sortTitle ?? "—" },
                  { term: "Artist", value: projection.artist ?? "—" },
                  { term: "Album artist", value: projection.albumArtist ?? "—" },
                  { term: "Album", value: projection.album ?? "—" },
                  { term: "Year", value: projection.year ?? "—" },
                  {
                    term: "Track · disc",
                    value:
                      projection.trackNumber !== undefined &&
                      projection.trackNumber !== null
                        ? `${projection.trackNumber} · ${projection.discNumber ?? "—"}`
                        : "—",
                  },
                  { term: "Genre", value: projection.genre ?? "—" },
                  { term: "Composer", value: projection.composer ?? "—" },
                  { term: "Comment", value: projection.comment ?? "—" },
                  { term: "BPM", value: projection.bpm ?? "—" },
                ]}
              />
              <div className="button-row">
                <Button
                  variant="primary"
                  icon={<IconMusic size={15} />}
                  pending={mutation.pending}
                  disabled={Boolean(disabledReason) || !tags.data?.asset}
                  onClick={async () => {
                    const result = await mutation.run();
                    if (result) {
                      notify({
                        tone: "success",
                        title:
                          result.status === "unchanged"
                            ? "Tags already current"
                            : "Tags written",
                        message:
                          result.status === "unchanged"
                            ? "The projection already matched the preferred media asset."
                            : "A new immutable media asset revision is now preferred.",
                      });
                      onWritten();
                    }
                  }}
                >
                  Write tags to preferred media
                </Button>
                {tags.data?.asset ? (
                  <StatusPill
                    tone="neutral"
                    label={`${tags.data.asset.format.toUpperCase()} · ${tags.data.asset.id.slice(0, 8)}`}
                  />
                ) : (
                  <StatusPill tone="warning" label="No preferred media" />
                )}
              </div>
              <p className="form-note">
                The rewrite uses a stream copy and publishes a new content-addressed
                object. Audio frames are not re-encoded and the previous asset remains
                registered.
              </p>
            </>
          ) : null}
        </AsyncBoundary>
        {mutation.error ? (
          <MutationError error={mutation.error} onReRead={tags.reload} />
        ) : null}
      </div>
    </Panel>
  );
}

export function GenrePicker({
  value,
  onChange,
  disabled,
  disabledReason,
}: {
  value: string[];
  onChange: (value: string[]) => void;
  disabled?: boolean;
  disabledReason?: string;
}) {
  const genres = useApiResource((signal) => listGenres(signal), "genre-registry");
  return (
    <div className="stack-sm">
      {disabledReason ? (
        <Notice tone="warning" title="Genre editing is unavailable">
          {disabledReason}
        </Notice>
      ) : null}
      <MultiSelect
        label="Canonical genres"
        description="The fixed installation vocabulary; free text is not invented."
        data={genres.data?.items.map((genre) => genre.name) ?? []}
        value={value}
        onChange={onChange}
        searchable
        clearable
        disabled={disabled || genres.status === "forbidden"}
        nothingFoundMessage="No canonical genre matched"
        maxDropdownHeight={260}
      />
    </div>
  );
}
