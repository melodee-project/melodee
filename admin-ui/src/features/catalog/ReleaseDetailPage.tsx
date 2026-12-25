import { useState } from "react";
import { NavLink, useNavigate, useParams } from "react-router";
import { Tabs } from "@mantine/core";
import {
  IconArrowsExchange,
  IconDisc,
  IconEdit,
  IconPhoto,
  IconSearch,
  IconShieldCheck,
  IconTrash,
} from "@tabler/icons-react";
import {
  getRelease,
  getReleaseLocks,
  repairReleaseFeatures,
} from "../../api/endpoints";
import type { Membership } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { EntityListenerPanel } from "./EntityListenerPanel";
import { useToast } from "../../design-system/Toast";
import {
  PageHeader,
  Panel,
  KeyValueList,
  StatusPill,
} from "../../design-system/layout";
import {
  AsyncBoundary,
  ForbiddenState,
  MutationError,
} from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button, LinkButton } from "../../design-system/Button";
import { OwnerArtworkPanel } from "./OwnerArtworkPanel";
import { CatalogDeleteDialog } from "./CatalogDeleteDialog";
import { ArtistCard } from "./CatalogCards";
import { ReleaseCurationDialog } from "./ReleaseCurationDialog";
import { CurationMembershipPanel } from "../curations/CurationMembershipPanel";
import { ReleaseAliasesPanel } from "./ReleaseAliasesPanel";
import { ReleaseMergeDialog } from "./ReleaseMergeDialog";
import { FindMusicbrainzReleaseDialog } from "./FindMusicbrainzReleaseDialog";
import { SearchOnMenu } from "./SearchOnMenu";
import { humanizeToken } from "../../shared/format";

const MEMBERSHIP_COLUMNS: ReadonlyArray<Column<Membership>> = [
  {
    key: "disc",
    header: "Disc",
    numeric: true,
    render: (membership) => membership.discNumber,
  },
  {
    key: "position",
    header: "Position",
    numeric: true,
    render: (membership) => membership.position,
  },
  {
    key: "title",
    header: "Track",
    render: (membership) => (
      <NavLink to={`/library/tracks/${membership.track.id}`} className="row-strong">
        {membership.displayTitle ?? membership.track.title}
      </NavLink>
    ),
  },
  {
    key: "addition",
    header: "Addition",
    render: (membership) =>
      membership.isAddition ? <StatusPill tone="info" label="Addition" /> : "No",
  },
  {
    key: "id",
    header: "Membership id",
    render: (membership) => <span className="id-cell">{membership.id}</span>,
  },
];

export function ReleaseDetailPage() {
  const { releaseId = "" } = useParams();
  const navigate = useNavigate();
  const [deleting, setDeleting] = useState(false);
  const [tab, setTab] = useState<"overview" | "curation" | "curation-lists">(
    "overview",
  );
  const [editing, setEditing] = useState(false);
  const [findingMbRelease, setFindingMbRelease] = useState(false);
  const [artworkVersion, setArtworkVersion] = useState(0);
  const [merging, setMerging] = useState(false);
  usePageTitle("Release detail");
  const capabilities = useCapabilities();
  const catalogDenied = capabilities.check("admin_catalog") === "denied";
  const release = useApiResource(
    (signal) => getRelease(releaseId, signal),
    `release:${releaseId}`,
  );
  const locks = useApiResource(
    (signal) => getReleaseLocks(releaseId, signal),
    `release-locks:${releaseId}`,
  );
  const repair = useMutation(() => repairReleaseFeatures(releaseId));
  const { notify } = useToast();

  return (
    <>
      <PageHeader
        title={release.data?.title ?? "Release detail"}
        eyebrow="Canonical Release"
        description={<span className="mono">{releaseId}</span>}
        actions={
          <>
            <LinkButton to="/library/releases">Back to Releases</LinkButton>
            <Button
              icon={<IconEdit size={15} />}
              disabled={catalogDenied || !release.data}
              onClick={() => setEditing(true)}
            >
              Edit release
            </Button>
            <Button
              variant="secondary"
              icon={<IconSearch size={15} />}
              disabled={
                catalogDenied || !release.data || !release.data.mainArtistMusicbrainzId
              }
              title={
                release.data && !release.data.mainArtistMusicbrainzId
                  ? "Set the Artist's MusicBrainz ID first"
                  : undefined
              }
              onClick={() => setFindingMbRelease(true)}
            >
              Find MusicBrainz Release
            </Button>
            <SearchOnMenu
              query={
                release.data
                  ? release.data.mainArtist?.name
                    ? `${release.data.mainArtist.name} ${release.data.title}`
                    : release.data.title
                  : ""
              }
              disabled={!release.data}
            />
            <LinkButton
              to={`/corrections/locks/release/${releaseId}`}
              icon={<IconShieldCheck size={15} />}
            >
              Locks
            </LinkButton>
            <LinkButton
              to={`/library/artwork/release/${releaseId}`}
              icon={<IconPhoto size={15} />}
            >
              Artwork
            </LinkButton>
            <Button
              variant="primary"
              icon={<IconArrowsExchange size={15} />}
              disabled={catalogDenied || !release.data}
              onClick={() => setMerging(true)}
            >
              Merge release
            </Button>
            <Button
              variant="danger"
              icon={<IconTrash size={15} />}
              disabled={catalogDenied}
              onClick={() => setDeleting(true)}
            >
              Delete release
            </Button>
          </>
        }
      />
      <CatalogDeleteDialog
        kind="release"
        id={releaseId}
        label={release.data?.title ?? "Release"}
        opened={deleting}
        onCancel={() => setDeleting(false)}
        onDeleted={() => navigate("/library/releases")}
      />
      {release.data ? (
        <ReleaseMergeDialog
          opened={merging}
          source={release.data}
          onClose={() => setMerging(false)}
          onMerged={(result) => {
            setMerging(false);
            navigate(`/library/releases/${result.targetReleaseId}`);
          }}
        />
      ) : null}
      {release.data ? (
        <ReleaseCurationDialog
          key={`${release.data.revision}:${release.data.musicbrainzReleaseId ?? ""}:${release.data.musicbrainzReleaseGroupId ?? ""}`}
          opened={editing}
          release={release.data}
          disabledReason={
            catalogDenied
              ? "The server reports that this account lacks admin_catalog."
              : undefined
          }
          onClose={() => setEditing(false)}
          onSaved={release.reload}
        />
      ) : null}
      {release.data && release.data.mainArtistMusicbrainzId ? (
        <FindMusicbrainzReleaseDialog
          key={`${release.data.id}:${release.data.revision}:${findingMbRelease ? "open" : "closed"}`}
          opened={findingMbRelease}
          release={release.data}
          artistMbid={release.data.mainArtistMusicbrainzId}
          onClose={() => setFindingMbRelease(false)}
          onSaved={(result) => {
            release.reload();
            if (result.coverFetched) {
              setArtworkVersion((v) => v + 1);
            }
          }}
        />
      ) : null}
      <AsyncBoundary
        status={release.status}
        error={release.error}
        data={release.data}
        onRetry={release.reload}
        forbiddenCapability="catalog read"
        stale={release.stale}
        updatedAt={release.updatedAt}
      >
        {release.data ? (
          <Tabs
            value={tab}
            onChange={(value) =>
              setTab(
                value === "curation"
                  ? "curation"
                  : value === "curation-lists"
                    ? "curation-lists"
                    : "overview",
              )
            }
          >
            <Tabs.List aria-label="Release views">
              <Tabs.Tab value="overview">Overview</Tabs.Tab>
              <Tabs.Tab value="curation">Curation</Tabs.Tab>
              <Tabs.Tab value="curation-lists">Curation lists</Tabs.Tab>
            </Tabs.List>
            <Tabs.Panel value="overview" pt="md">
              <div className="split">
                <div className="stack">
                  <Panel title="Release metadata" icon={<IconDisc size={17} />}>
                    <KeyValueList
                      items={[
                        { term: "Title", value: <strong>{release.data.title}</strong> },
                        { term: "Main artist", value: release.data.mainArtist.name },
                        {
                          term: "Kind",
                          value: (
                            <StatusPill
                              tone={
                                release.data.kind === "virtual" ? "primary" : "neutral"
                              }
                              label={humanizeToken(release.data.kind)}
                            />
                          ),
                        },
                        {
                          term: "Classification",
                          value: humanizeToken(release.data.classification),
                        },
                        { term: "Original year", value: release.data.originalYear },
                        { term: "Revision", value: release.data.revision },
                        {
                          term: "Release id",
                          value: <span className="mono-block">{release.data.id}</span>,
                        },
                        {
                          term: "MusicBrainz Release ID",
                          value: release.data.musicbrainzReleaseId ? (
                            <a
                              className="mono"
                              href={`https://musicbrainz.org/release/${release.data.musicbrainzReleaseId}`}
                              target="_blank"
                              rel="noreferrer"
                            >
                              {release.data.musicbrainzReleaseId}
                            </a>
                          ) : (
                            "Not set"
                          ),
                        },
                        {
                          term: "MusicBrainz Release Group ID",
                          value: release.data.musicbrainzReleaseGroupId ? (
                            <a
                              className="mono"
                              href={`https://musicbrainz.org/release-group/${release.data.musicbrainzReleaseGroupId}`}
                              target="_blank"
                              rel="noreferrer"
                            >
                              {release.data.musicbrainzReleaseGroupId}
                            </a>
                          ) : (
                            "Not set"
                          ),
                        },
                      ]}
                    />
                    <p className="muted-block" style={{ marginTop: 10 }}>
                      Original year is stable canonical metadata. Codec and bitrate
                      belong to physical assets, not to the Release.
                    </p>
                  </Panel>

                  <ArtistCard
                    artist={release.data.mainArtist}
                    to={`/library/artists/${release.data.mainArtist.id}`}
                  />

                  <EntityListenerPanel kind="release" id={releaseId} />

                  <Panel title="Track memberships" icon={<IconDisc size={17} />} flush>
                    <DataTable
                      rows={release.data.tracks}
                      columns={MEMBERSHIP_COLUMNS}
                      rowKey={(membership) => membership.id}
                      caption="Ordered Track memberships returned with the Release"
                      minWidth={760}
                      empty={
                        <div className="empty">No Track memberships were returned.</div>
                      }
                    />
                  </Panel>
                </div>

                <div className="stack">
                  <Panel
                    title="Artwork"
                    icon={<IconPhoto size={17} />}
                    actions={
                      <LinkButton to={`/library/artwork/release/${releaseId}`}>
                        Manage
                      </LinkButton>
                    }
                  >
                    <OwnerArtworkPanel
                      key={`release:${releaseId}:${artworkVersion}`}
                      ownerKind="release"
                      ownerId={releaseId}
                    />
                  </Panel>

                  <Panel
                    title="Active locks"
                    icon={<IconShieldCheck size={17} />}
                    actions={
                      <LinkButton to={`/corrections/locks/release/${releaseId}`}>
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
                              No active Release field locks were returned.
                            </p>
                          ) : (
                            <KeyValueList
                              items={locks.data.map((lock) => ({
                                term: humanizeToken(lock.field),
                                value: lock.value,
                              }))}
                            />
                          )
                        ) : null}
                      </AsyncBoundary>
                    )}
                  </Panel>

                  <Panel title="Release classification semantics">
                    <p className="muted-block">
                      Classification is revisioned. The server rejects a stale revision;
                      the UI then re-reads the current value and asks the operator to
                      compare before submitting again. No automatic overwrite is
                      performed.
                    </p>
                  </Panel>
                </div>
              </div>
            </Tabs.Panel>
            <Tabs.Panel value="curation" pt="md">
              <div className="split">
                <div className="stack">
                  <Panel
                    title="Curate Release metadata"
                    icon={<IconEdit size={17} />}
                    actions={
                      <span className="button-row">
                        <Button
                          icon={<IconEdit size={15} />}
                          disabled={catalogDenied}
                          onClick={() => setEditing(true)}
                        >
                          Edit release
                        </Button>
                        <Button
                          pending={repair.pending}
                          disabled={catalogDenied}
                          onClick={async () => {
                            const result = await repair.run();
                            if (result) {
                              notify({
                                tone: "success",
                                title: "Featured-artist repair finished",
                                message: `${result.tracksCorrected} tracks corrected · ${result.creditsAdded} credits added · ${result.tracksSkippedLocked} locked skipped · ${result.tracksSkippedConflict} conflicts skipped`,
                              });
                              release.reload();
                            }
                          }}
                        >
                          Repair featured artists
                        </Button>
                      </span>
                    }
                  >
                    <p>
                      Edit the Release title, kind, classification, original year and
                      main Artist together in one revision-checked dialog.
                    </p>
                    <p className="muted-block">
                      Track memberships, credits, listener state and artwork have their
                      own controls. Fields supplied by metadata providers remain
                      evidence rather than editable canonical values.
                    </p>
                    {repair.error ? (
                      <MutationError error={repair.error} onReRead={release.reload} />
                    ) : null}
                  </Panel>
                  <ReleaseAliasesPanel
                    releaseId={releaseId}
                    denied={catalogDenied}
                    onChanged={release.reload}
                  />
                </div>
                <div className="stack">
                  <Panel title="Related data">
                    <div className="button-row">
                      <LinkButton to={`/library/artwork/release/${releaseId}`}>
                        Release artwork
                      </LinkButton>
                      <LinkButton to={`/library/artists/${release.data.mainArtist.id}`}>
                        Main Artist
                      </LinkButton>
                    </div>
                  </Panel>
                </div>
              </div>
            </Tabs.Panel>
            <Tabs.Panel value="curation-lists" pt="md">
              <CurationMembershipPanel owner="release" id={releaseId} />
            </Tabs.Panel>
          </Tabs>
        ) : null}
      </AsyncBoundary>
    </>
  );
}
