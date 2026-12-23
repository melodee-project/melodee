import { useState } from "react";
import { useNavigate, useParams } from "react-router";
import { Select, Tabs, TextInput } from "@mantine/core";
import {
  IconArrowsExchange,
  IconCheck,
  IconEdit,
  IconPhoto,
  IconPlus,
  IconSearch,
  IconShieldCheck,
  IconTrash,
  IconUser,
} from "@tabler/icons-react";
import {
  adminListArtistRelationships,
  createArtistAlias,
  getArtist,
  getArtistLocks,
  recordMatchDecision,
  updateArtist,
} from "../../api/endpoints";
import type { ArtistDetail, Lock } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { usePaginationConfig } from "../../shared/pagination";
import { useMutation } from "../../shared/useMutation";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { EntityListenerPanel } from "./EntityListenerPanel";
import { useToast } from "../../design-system/Toast";
import {
  PageHeader,
  Panel,
  Notice,
  KeyValueList,
  StatusPill,
} from "../../design-system/layout";
import {
  AsyncBoundary,
  ForbiddenState,
  MutationError,
} from "../../design-system/AsyncBoundary";
import { formatDateTime } from "../../shared/format";
import { Button, LinkButton } from "../../design-system/Button";
import { OwnerArtworkPanel } from "./OwnerArtworkPanel";
import { ArtistReleasesPanel } from "./ArtistReleasesPanel";
import { ArtistRelationshipsPanel } from "./ArtistRelationshipsPanel";
import { ArtistCard } from "./CatalogCards";
import { CatalogDeleteDialog } from "./CatalogDeleteDialog";
import { ArtistMergeDialog } from "./ArtistMergeDialog";
import { ArtistCurationDialog } from "./ArtistCurationDialog";
import { FindMusicbrainzIdDialog } from "./FindMusicbrainzIdDialog";
import { humanizeToken } from "../../shared/format";

function AliasForm({ artistId, onSaved }: { artistId: string; onSaved: () => void }) {
  const [name, setName] = useState("");
  const [scope, setScope] = useState("");
  const [attempted, setAttempted] = useState(false);
  const mutation = useMutation((input: { name: string; scope: string }) =>
    createArtistAlias(artistId, input.name, input.scope),
  );
  const { notify } = useToast();
  const nameInvalid = name.trim().length === 0;
  const scopeInvalid = scope.trim().length === 0;

  return (
    <div className="stack-sm">
      <div className="form-grid">
        <div className="field">
          <label htmlFor="alias-name">
            Alias name <span className="field-required">*</span>
          </label>
          <TextInput
            id="alias-name"
            value={name}
            onChange={(event) => setName(event.currentTarget.value)}
            maxLength={1000}
            aria-required="true"
            aria-invalid={attempted && nameInvalid ? true : undefined}
          />
          <small>
            Display text asserted for this canonical Artist; 1–1,000 characters.
          </small>
        </div>
        <div className="field">
          <label htmlFor="alias-scope">
            Scope <span className="field-required">*</span>
          </label>
          <TextInput
            id="alias-scope"
            value={scope}
            onChange={(event) => setScope(event.currentTarget.value)}
            placeholder="e.g. musicbrainz"
            maxLength={200}
            aria-required="true"
            aria-invalid={attempted && scopeInvalid ? true : undefined}
          />
          <small>
            A non-empty scope namespace. The API validates the alias; the UI does not
            invent an enum because the contract publishes none.
          </small>
        </div>
      </div>
      {mutation.error ? <MutationError error={mutation.error} /> : null}
      <div className="button-row">
        <Button
          variant="primary"
          icon={<IconPlus size={15} />}
          pending={mutation.pending}
          onClick={async () => {
            setAttempted(true);
            if (nameInvalid || scopeInvalid) return;
            const result = await mutation.run({
              name: name.trim(),
              scope: scope.trim(),
            });
            if (result !== null) {
              notify({
                tone: "success",
                title: "Artist alias created",
                message: "The server accepted the alias.",
              });
              setName("");
              setScope("");
              setAttempted(false);
              onSaved();
            }
          }}
        >
          Create alias
        </Button>
      </div>
      <p className="form-note">
        The pinned API supports alias creation but publishes no complete alias inventory
        or delete operation, so no fabricated alias list is shown here.
      </p>
    </div>
  );
}

function MatchDecisionForm({
  artistId,
  onSaved,
}: {
  artistId: string;
  onSaved: () => void;
}) {
  const [scopeNamespace, setNamespace] = useState("");
  const [scopeValue, setScopeValue] = useState("");
  const [decision, setDecision] = useState<"accept" | "reject">("accept");
  const [evidenceRef, setEvidenceRef] = useState("");
  const [reason, setReason] = useState("");
  const [attempted, setAttempted] = useState(false);
  const mutation = useMutation(
    (input: {
      scopeNamespace: string;
      scopeValue: string;
      decision: "accept" | "reject";
      evidenceRef: string | null;
      reason: string;
    }) =>
      recordMatchDecision({
        ...input,
        subjectKind: "artist",
        subjectId: artistId,
      }),
  );
  const { notify } = useToast();
  const invalid =
    scopeNamespace.trim().length === 0 ||
    scopeValue.trim().length === 0 ||
    reason.trim().length < 3;

  return (
    <div className="stack-sm">
      <div className="form-grid">
        <div className="field">
          <label htmlFor="match-namespace">
            Scope namespace <span className="field-required">*</span>
          </label>
          <TextInput
            id="match-namespace"
            value={scopeNamespace}
            onChange={(event) => setNamespace(event.currentTarget.value)}
            placeholder="e.g. musicbrainz"
          />
        </div>
        <div className="field">
          <label htmlFor="match-value">
            Scope value <span className="field-required">*</span>
          </label>
          <TextInput
            id="match-value"
            value={scopeValue}
            onChange={(event) => setScopeValue(event.currentTarget.value)}
            placeholder="e.g. artist id in that namespace"
          />
        </div>
        <div className="field">
          <label htmlFor="match-decision">
            Decision <span className="field-required">*</span>
          </label>
          <Select
            id="match-decision"
            data={[
              { value: "accept", label: "Accept" },
              { value: "reject", label: "Reject" },
            ]}
            value={decision}
            onChange={(value) => setDecision(value === "reject" ? "reject" : "accept")}
            allowDeselect={false}
          />
        </div>
        <div className="field">
          <label htmlFor="match-evidence">Evidence reference</label>
          <TextInput
            id="match-evidence"
            value={evidenceRef}
            onChange={(event) => setEvidenceRef(event.currentTarget.value)}
            placeholder="Optional evidence reference"
          />
        </div>
        <div className="field" style={{ gridColumn: "1 / -1" }}>
          <label htmlFor="match-reason">
            Reason <span className="field-required">*</span>
          </label>
          <TextInput
            id="match-reason"
            value={reason}
            onChange={(event) => setReason(event.currentTarget.value)}
            maxLength={500}
          />
        </div>
      </div>
      {mutation.error ? <MutationError error={mutation.error} /> : null}
      <div className="button-row">
        <Button
          variant="primary"
          icon={<IconShieldCheck size={15} />}
          pending={mutation.pending}
          onClick={async () => {
            setAttempted(true);
            if (invalid) return;
            const result = await mutation.run({
              scopeNamespace: scopeNamespace.trim(),
              scopeValue: scopeValue.trim(),
              decision,
              evidenceRef: evidenceRef.trim() ? evidenceRef.trim() : null,
              reason: reason.trim(),
            });
            if (result) {
              notify({
                tone: "success",
                title: "Match decision recorded",
                message: `Server decision: ${result.decision}`,
              });
              setScopeValue("");
              setReason("");
              setEvidenceRef("");
              setAttempted(false);
              onSaved();
            }
          }}
        >
          Record match decision
        </Button>
      </div>
      {attempted && invalid ? (
        <Notice tone="warning" title="Required fields are missing">
          Enter a scope namespace, scope value and a reason of at least 3 characters.
          The subject is always this Artist id.
        </Notice>
      ) : null}
      <p className="form-note">
        A match decision is scoped evidence. Accepting it does not automatically merge
        unrelated catalog records.
      </p>
    </div>
  );
}

function ArtistEditForm({
  artist,
  disabledReason,
  onSaved,
}: {
  artist: ArtistDetail;
  disabledReason?: string;
  onSaved: () => void;
}) {
  const [displayName, setDisplayName] = useState(artist.name);
  const [sortName, setSortName] = useState(artist.sortName ?? "");
  const [kind, setKind] = useState<string>(artist.kind);
  const [attempted, setAttempted] = useState(false);
  const mutation = useMutation(
    (input: {
      revision: number;
      displayName?: string;
      sortName?: string | null;
      kind?: string;
    }) => updateArtist(artist.id, input),
  );
  const { notify } = useToast();
  const invalid = displayName.trim().length === 0;

  return (
    <div className="stack-sm">
      {disabledReason ? (
        <Notice tone="warning" title="Editing is not available">
          {disabledReason}
        </Notice>
      ) : null}
      <div className="form-grid">
        <div className="field">
          <label htmlFor="artist-edit-name">
            Display name <span className="field-required">*</span>
          </label>
          <TextInput
            id="artist-edit-name"
            value={displayName}
            onChange={(event) => setDisplayName(event.currentTarget.value)}
            maxLength={1000}
            aria-required="true"
            aria-invalid={attempted && invalid ? true : undefined}
            disabled={Boolean(disabledReason) || mutation.pending}
          />
        </div>
        <div className="field">
          <label htmlFor="artist-edit-sort">Sort name</label>
          <TextInput
            id="artist-edit-sort"
            value={sortName}
            onChange={(event) => setSortName(event.currentTarget.value)}
            maxLength={1000}
            disabled={Boolean(disabledReason) || mutation.pending}
          />
          <small>An empty value clears the stored sort name.</small>
        </div>
        <div className="field">
          <label htmlFor="artist-edit-kind">Kind</label>
          <Select
            id="artist-edit-kind"
            data={["person", "group", "ensemble", "orchestra", "choir", "organization"]}
            value={kind}
            onChange={(value) => setKind(value ?? kind)}
            allowDeselect={false}
            disabled={Boolean(disabledReason) || mutation.pending}
          />
        </div>
      </div>
      {mutation.error ? (
        <MutationError error={mutation.error} onReRead={onSaved} />
      ) : null}
      <div className="button-row">
        <Button
          variant="primary"
          icon={<IconCheck size={15} />}
          pending={mutation.pending}
          disabled={Boolean(disabledReason)}
          onClick={async () => {
            setAttempted(true);
            if (invalid) return;
            const result = await mutation.run({
              revision: artist.revision,
              displayName: displayName.trim(),
              sortName: sortName.trim() ? sortName.trim() : null,
              kind,
            });
            if (result) {
              notify({
                tone: "success",
                title: "Artist corrected",
                message: `Server revision ${result.revision}.`,
              });
              setAttempted(false);
              onSaved();
            }
          }}
        >
          Save Artist
        </Button>
        <Button
          onClick={() => {
            setDisplayName(artist.name);
            setSortName(artist.sortName ?? "");
            setKind(artist.kind);
            mutation.reset();
          }}
          disabled={mutation.pending}
        >
          Reset draft
        </Button>
        <span className="form-note">
          Conditional on revision {artist.revision}. A stale revision is reported as a
          conflict and never overwrites another edit.
        </span>
      </div>
    </div>
  );
}

export function ArtistDetailPage() {
  const { artistId = "" } = useParams();
  const navigate = useNavigate();
  const { defaultPageSize, maxPageSize } = usePaginationConfig();
  const [cursor, setCursor] = useState<string | null>(null);
  const [limitOverride, setLimitOverride] = useState<number | null>(null);
  const pageSize = Math.min(limitOverride ?? defaultPageSize, maxPageSize);
  const [artworkFilter, setArtworkFilter] = useState<"all" | "missing">("all");
  const [deleting, setDeleting] = useState(false);
  const [editing, setEditing] = useState(false);
  const [findingMbid, setFindingMbid] = useState(false);
  const [merging, setMerging] = useState(false);
  const [tab, setTab] = useState<"overview" | "curation">("overview");
  const [curationTab, setCurationTab] = useState<"identity" | "relationships">(
    "identity",
  );
  const { notify } = useToast();
  const capabilities = useCapabilities();
  const catalogDenied = capabilities.check("admin_catalog") === "denied";
  const artist = useApiResource(
    (signal) => getArtist(artistId, pageSize, cursor, artworkFilter, signal),
    `artist:${artistId}:${pageSize}:${cursor ?? ""}:${artworkFilter}`,
  );
  const locks = useApiResource(
    (signal) => getArtistLocks(artistId, signal),
    `artist-locks:${artistId}`,
  );
  const relationships = useApiResource(
    (signal) => adminListArtistRelationships(artistId, signal),
    `artist-relationships:${artistId}`,
    { enabled: Boolean(artistId) && !catalogDenied },
  );
  const activeRelationships = (relationships.data?.items ?? []).filter(
    (rel) => rel.verificationStatus !== "rejected",
  );
  const memberOfRelationships = activeRelationships.filter(
    (rel) => rel.relationshipType === "member_of" && rel.direction === "outgoing",
  );
  const memberRelationships = activeRelationships.filter(
    (rel) => rel.relationshipType === "member_of" && rel.direction === "incoming",
  );
  const otherRelationships = activeRelationships.filter(
    (rel) => rel.relationshipType !== "member_of",
  );
  usePageTitle(artist.data ? `Artist · ${artist.data.name}` : "Artist detail");

  return (
    <>
      <PageHeader
        title={artist.data?.name ?? "Artist detail"}
        eyebrow="Canonical Artist"
        description={<span className="mono">{artistId}</span>}
        actions={
          <>
            <LinkButton to="/library/artists">Back to Artists</LinkButton>
            <Button
              icon={<IconEdit size={15} />}
              disabled={catalogDenied || !artist.data}
              onClick={() => setEditing(true)}
            >
              Edit artist
            </Button>
            <Button
              variant="secondary"
              icon={<IconSearch size={15} />}
              disabled={catalogDenied || !artist.data}
              onClick={() => setFindingMbid(true)}
            >
              Find MusicBrainz ID
            </Button>
            <LinkButton to={`/library/artwork/artist/${artistId}`}>Artwork</LinkButton>
            <LinkButton to={`/corrections/locks/artist/${artistId}`}>Locks</LinkButton>
            <Button
              variant="primary"
              icon={<IconArrowsExchange size={15} />}
              disabled={catalogDenied || !artist.data}
              onClick={() => setMerging(true)}
            >
              Merge artist
            </Button>
            <Button
              variant="danger"
              icon={<IconTrash size={15} />}
              disabled={catalogDenied}
              onClick={() => setDeleting(true)}
            >
              Delete artist
            </Button>
          </>
        }
      />

      {artist.data ? (
        <ArtistCurationDialog
          key={`${artist.data.revision}:${artist.data.musicbrainzId ?? ""}:${artist.data.wikidataId ?? ""}`}
          opened={editing}
          artist={artist.data}
          disabledReason={
            catalogDenied
              ? "The server reports that this account lacks admin_catalog."
              : undefined
          }
          onClose={() => setEditing(false)}
          onSaved={artist.reload}
        />
      ) : null}
      {artist.data ? (
        <FindMusicbrainzIdDialog
          key={`${artist.data.id}:${artist.data.revision}:${findingMbid ? "open" : "closed"}`}
          opened={findingMbid}
          artist={artist.data}
          onClose={() => setFindingMbid(false)}
          onSaved={artist.reload}
        />
      ) : null}
      {artist.data ? (
        <ArtistMergeDialog
          opened={merging}
          source={artist.data}
          onClose={() => setMerging(false)}
          onMerged={(report) => {
            setMerging(false);
            notify({
              tone: "success",
              title: "Artist merged",
              message: `${report.sourceArtistName} → ${report.targetArtistName}`,
            });
            navigate(`/library/artists/${report.targetArtistId}`);
          }}
        />
      ) : null}
      <CatalogDeleteDialog
        kind="artist"
        id={artistId}
        label={artist.data?.name ?? "Artist"}
        opened={deleting}
        onCancel={() => setDeleting(false)}
        onDeleted={() => navigate("/library/artists")}
      />
      <AsyncBoundary
        status={artist.status}
        error={artist.error}
        data={artist.data}
        onRetry={artist.reload}
        forbiddenCapability="catalog read"
        stale={artist.stale}
        updatedAt={artist.updatedAt}
      >
        {artist.data ? (
          <Tabs
            value={tab}
            onChange={(value) => setTab(value === "curation" ? "curation" : "overview")}
          >
            <Tabs.List aria-label="Artist views">
              <Tabs.Tab value="overview">Overview</Tabs.Tab>
              <Tabs.Tab value="curation">Curation</Tabs.Tab>
            </Tabs.List>
            <Tabs.Panel value="overview" pt="md">
              <div className="split">
                <div className="stack">
                  <Panel title="Identity" icon={<IconUser size={17} />}>
                    <KeyValueList
                      items={[
                        {
                          term: "Canonical name",
                          value: <strong>{artist.data.name}</strong>,
                        },
                        {
                          term: "Artist id",
                          value: <span className="mono-block">{artist.data.id}</span>,
                        },
                        { term: "Kind", value: humanizeToken(artist.data.kind) },
                        {
                          term: "Sort name",
                          value: artist.data.sortName ?? "Not set",
                        },
                        { term: "Revision", value: artist.data.revision },
                        {
                          term: "MusicBrainz ID",
                          value: artist.data.musicbrainzId ? (
                            <a
                              className="mono"
                              href={`https://musicbrainz.org/artist/${artist.data.musicbrainzId}`}
                              target="_blank"
                              rel="noreferrer"
                            >
                              {artist.data.musicbrainzId}
                            </a>
                          ) : (
                            "Not set"
                          ),
                        },
                        {
                          term: "Wikidata QID",
                          value: artist.data.wikidataId ? (
                            <a
                              className="mono"
                              href={`https://www.wikidata.org/wiki/${artist.data.wikidataId}`}
                              target="_blank"
                              rel="noreferrer"
                            >
                              {artist.data.wikidataId}
                            </a>
                          ) : (
                            "Not set"
                          ),
                        },
                        {
                          term: "Participation",
                          value: `${artist.data.releaseCount} Releases · ${artist.data.trackCreditCount} Track credits`,
                        },
                        ...(memberOfRelationships.length > 0
                          ? [
                              {
                                term: "Member of",
                                value: (
                                  <div
                                    style={{
                                      display: "flex",
                                      flexWrap: "wrap",
                                      gap: "0.5rem",
                                    }}
                                  >
                                    {memberOfRelationships.map((rel) => (
                                      <ArtistCard
                                        key={rel.id}
                                        artist={{
                                          id: rel.relatedArtistId,
                                          name: rel.relatedArtistName,
                                        }}
                                        to={`/library/artists/${rel.relatedArtistId}`}
                                        eyebrow={
                                          rel.ended ? "Former member of" : "Member of"
                                        }
                                      />
                                    ))}
                                  </div>
                                ),
                              },
                            ]
                          : []),
                        ...(memberRelationships.length > 0
                          ? [
                              {
                                term: "Members",
                                value: (
                                  <div
                                    style={{
                                      display: "flex",
                                      flexWrap: "wrap",
                                      gap: "0.5rem",
                                    }}
                                  >
                                    {memberRelationships.map((rel) => (
                                      <ArtistCard
                                        key={rel.id}
                                        artist={{
                                          id: rel.relatedArtistId,
                                          name: rel.relatedArtistName,
                                        }}
                                        to={`/library/artists/${rel.relatedArtistId}`}
                                        eyebrow={rel.ended ? "Former member" : "Member"}
                                      />
                                    ))}
                                  </div>
                                ),
                              },
                            ]
                          : []),
                        ...(otherRelationships.length > 0
                          ? [
                              {
                                term: "Relationships",
                                value: (
                                  <div
                                    style={{
                                      display: "flex",
                                      flexWrap: "wrap",
                                      gap: "0.5rem",
                                    }}
                                  >
                                    {otherRelationships.map((rel) => (
                                      <ArtistCard
                                        key={rel.id}
                                        artist={{
                                          id: rel.relatedArtistId,
                                          name: rel.relatedArtistName,
                                        }}
                                        to={`/library/artists/${rel.relatedArtistId}`}
                                        eyebrow={rel.label}
                                      />
                                    ))}
                                  </div>
                                ),
                              },
                            ]
                          : []),
                      ]}
                    />
                  </Panel>

                  <ArtistReleasesPanel
                    key={artistId}
                    artistId={artistId}
                    artistName={artist.data.name}
                    artistRevision={artist.data.revision}
                    artistMusicbrainzId={artist.data.musicbrainzId ?? null}
                    releases={artist.data.releases.items}
                    releaseCount={artist.data.releaseCount}
                    cursor={cursor}
                    nextCursor={artist.data.releases.nextCursor ?? null}
                    pageSize={pageSize}
                    onPageSizeChange={(nextLimit) => {
                      setLimitOverride(nextLimit);
                      setCursor(null);
                    }}
                    filter={artworkFilter}
                    onFilterChange={(next) => {
                      setArtworkFilter(next);
                      setCursor(null);
                    }}
                    onCursorChange={setCursor}
                    onReload={artist.reload}
                  />
                </div>

                <aside className="stack" aria-label="Artist context">
                  <Panel
                    title="Artwork"
                    icon={<IconPhoto size={17} />}
                    actions={
                      <LinkButton to={`/library/artwork/artist/${artistId}`}>
                        Manage
                      </LinkButton>
                    }
                  >
                    <OwnerArtworkPanel
                      key={`artist:${artistId}`}
                      ownerKind="artist"
                      ownerId={artistId}
                    />
                  </Panel>

                  <EntityListenerPanel kind="artist" id={artistId} compact />

                  <Panel
                    title="Field locks"
                    icon={<IconShieldCheck size={17} />}
                    actions={
                      <LinkButton to={`/corrections/locks/artist/${artistId}`}>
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
                          locks.data.length === 0 ? (
                            <p className="muted-block">
                              No active Artist field locks were returned.
                            </p>
                          ) : (
                            <div className="stack-sm">
                              {locks.data.map((lock: Lock) => (
                                <div className="row-between" key={lock.field}>
                                  <span>
                                    <strong>{humanizeToken(lock.field)}</strong>
                                    <span className="cell-sub">{lock.value}</span>
                                  </span>
                                  <StatusPill tone="warning" label="Locked" />
                                </div>
                              ))}
                            </div>
                          )
                        ) : null}
                      </AsyncBoundary>
                    )}
                  </Panel>

                  <p className="subtle tiny">
                    This page loads the Artist from the API on a cold link and after
                    reload; it never depends on in-memory list navigation. Last updated{" "}
                    {artist.updatedAt ? formatDateTime(artist.updatedAt) : "—"}.
                  </p>
                </aside>
              </div>
            </Tabs.Panel>
            <Tabs.Panel value="curation" pt="md">
              <Tabs
                value={curationTab}
                onChange={(value) =>
                  setCurationTab(
                    value === "relationships" ? "relationships" : "identity",
                  )
                }
              >
                <Tabs.List aria-label="Curation views">
                  <Tabs.Tab value="identity">Identity &amp; Aliases</Tabs.Tab>
                  <Tabs.Tab value="relationships">Relationships</Tabs.Tab>
                </Tabs.List>
                <Tabs.Panel value="identity" pt="md">
                  <div className="split">
                    <div className="stack">
                      <Panel title="Canonical identity" icon={<IconEdit size={17} />}>
                        <p>
                          Curate the canonical display name, sort name and Artist kind.
                          Changes use the revision and field-lock rules enforced by the
                          API.
                        </p>
                      </Panel>
                      <Panel
                        title="Correct canonical identity"
                        icon={<IconShieldCheck size={17} />}
                      >
                        {catalogDenied ? (
                          <ForbiddenState
                            capability="admin_catalog"
                            retry={artist.reload}
                          />
                        ) : (
                          <ArtistEditForm
                            key={`${artist.data.revision}:${artist.data.name}`}
                            artist={artist.data}
                            disabledReason={
                              catalogDenied
                                ? "The server reports that this account lacks admin_catalog."
                                : undefined
                            }
                            onSaved={artist.reload}
                          />
                        )}
                      </Panel>
                      <Panel title="Aliases" icon={<IconPlus size={17} />}>
                        {artist.data.aliases.length === 0 ? (
                          <p className="muted-block">
                            No aliases were returned for this Artist.
                          </p>
                        ) : (
                          <div className="stack-sm">
                            {artist.data.aliases.map((alias) => (
                              <div
                                className="row-between"
                                key={`${alias.scope}:${alias.name}`}
                              >
                                <strong>{alias.name}</strong>
                                <span className="muted small">{alias.scope}</span>
                              </div>
                            ))}
                          </div>
                        )}
                      </Panel>

                      <Panel title="Create alias" icon={<IconPlus size={17} />}>
                        {catalogDenied ? (
                          <ForbiddenState
                            capability="admin_catalog"
                            retry={artist.reload}
                          />
                        ) : (
                          <AliasForm artistId={artistId} onSaved={artist.reload} />
                        )}
                      </Panel>

                      <Panel
                        title="Record match decision"
                        icon={<IconShieldCheck size={17} />}
                      >
                        {catalogDenied ? (
                          <ForbiddenState
                            capability="admin_catalog"
                            retry={artist.reload}
                          />
                        ) : (
                          <MatchDecisionForm
                            artistId={artistId}
                            onSaved={artist.reload}
                          />
                        )}
                      </Panel>
                    </div>
                    <div className="stack">
                      <Panel title="Related artist data">
                        <p className="muted-block">
                          Aliases, relationships, artwork and match evidence have their
                          own controls and independent evidence or lock rules. They are
                          not silently folded into the canonical-identity save.
                        </p>
                        <div className="button-row">
                          <LinkButton to={`/library/artwork/artist/${artistId}`}>
                            Artist artwork
                          </LinkButton>
                        </div>
                      </Panel>
                    </div>
                  </div>
                </Tabs.Panel>
                <Tabs.Panel value="relationships" pt="md">
                  <ArtistRelationshipsPanel
                    artistId={artistId}
                    catalogDenied={catalogDenied}
                    onChanged={relationships.reload}
                  />
                </Tabs.Panel>
              </Tabs>
            </Tabs.Panel>
          </Tabs>
        ) : null}
      </AsyncBoundary>
    </>
  );
}
