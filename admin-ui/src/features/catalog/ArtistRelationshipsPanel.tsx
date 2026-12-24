import { useState, type FormEvent } from "react";
import { Link } from "react-router";
import { Checkbox, Modal, Select, TextInput } from "@mantine/core";
import {
  IconCheck,
  IconLink,
  IconPlus,
  IconSearch,
  IconTrash,
  IconX,
} from "@tabler/icons-react";
import {
  adminCreateArtistRelationship,
  adminDeleteArtistRelationship,
  adminListArtistRelationships,
  adminUpdateArtistRelationship,
  searchCatalogPage,
  type ArtistRelationshipDto,
} from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useToast } from "../../design-system/Toast";
import { Panel, StatusPill } from "../../design-system/layout";
import {
  AsyncBoundary,
  EmptyState,
  ForbiddenState,
  MutationError,
} from "../../design-system/AsyncBoundary";
import { DataTable } from "../../design-system/DataTable";
import { Button } from "../../design-system/Button";

const RELATIONSHIP_TYPE_OPTIONS = [
  { value: "member_of", label: "Member of" },
  { value: "founder_of", label: "Founded" },
  { value: "leader_of", label: "Leads / Led" },
  { value: "contributor_to", label: "Contributor to" },
  { value: "collaborates_with", label: "Collaborates with (symmetric)" },
  { value: "side_project_of", label: "Side project of" },
  { value: "backing_band_of", label: "Backing band for" },
  { value: "successor_of", label: "Successor of" },
];

const DIRECTION_OPTIONS = [
  { value: "outgoing", label: "Outgoing (this Artist → related Artist)" },
  { value: "incoming", label: "Incoming (related Artist → this Artist)" },
];

function formatPeriod(rel: ArtistRelationshipDto): string {
  const fmt = (y?: number, m?: number, d?: number) => {
    if (!y) return "";
    if (!m) return String(y);
    const mm = String(m).padStart(2, "0");
    if (!d) return `${y}-${mm}`;
    return `${y}-${mm}-${String(d).padStart(2, "0")}`;
  };
  const s = fmt(rel.startYear, rel.startMonth, rel.startDay);
  const e = fmt(rel.endYear, rel.endMonth, rel.endDay);
  if (s && e) return `${s} – ${e}`;
  if (s && rel.ended) return `${s} – ended`;
  if (s) return `${s} – present`;
  if (e) return `until ${e}`;
  return rel.ended ? "Former" : "—";
}

function verificationTone(status: string): "success" | "danger" | "warning" {
  if (status === "verified") return "success";
  if (status === "rejected") return "danger";
  return "warning";
}

export function ArtistRelationshipsPanel({
  artistId,
  catalogDenied,
  onChanged,
}: {
  artistId: string;
  catalogDenied: boolean;
  onChanged?: () => void;
}) {
  const { notify } = useToast();
  const resource = useApiResource(
    (signal) => adminListArtistRelationships(artistId, signal),
    artistId,
    { enabled: !catalogDenied },
  );

  // Search-to-add dialog state
  const [searchOpen, setSearchOpen] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [hasSearched, setHasSearched] = useState(false);
  const [searchResults, setSearchResults] = useState<
    Array<{ id: string; name: string }>
  >([]);
  const [selectedArtist, setSelectedArtist] = useState<{
    id: string;
    name: string;
  } | null>(null);
  const [relationshipType, setRelationshipType] = useState<string>("member_of");
  const [direction, setDirection] = useState<"outgoing" | "incoming">("outgoing");
  const [startYear, setStartYear] = useState("");
  const [endYear, setEndYear] = useState("");
  const [ended, setEnded] = useState(false);
  const [notes, setNotes] = useState("");
  const [evidenceSummary, setEvidenceSummary] = useState("");
  const [verifyOnCreate, setVerifyOnCreate] = useState(true);

  const searchMutation = useMutation(async (q: string) => {
    const res = await searchCatalogPage(q, "artists", 25, null);
    return res.artists ?? [];
  });

  const createMutation = useMutation(
    (payload: Parameters<typeof adminCreateArtistRelationship>[1]) =>
      adminCreateArtistRelationship(artistId, payload),
  );

  const updateMutation = useMutation(
    (input: {
      id: string;
      patch: Parameters<typeof adminUpdateArtistRelationship>[1];
    }) => adminUpdateArtistRelationship(input.id, input.patch),
  );

  const deleteMutation = useMutation((id: string) => adminDeleteArtistRelationship(id));

  const runSearch = async (queryText: string) => {
    const trimmed = queryText.trim();
    if (!trimmed) return;
    setHasSearched(true);
    const hits = await searchMutation.run(trimmed);
    if (hits) {
      setSearchResults(hits.filter((a) => a.id !== artistId));
    }
  };

  const openSearchDialog = () => {
    setSearchOpen(true);
    if (searchQuery.trim()) {
      void runSearch(searchQuery);
    }
  };

  const handleSearchSubmit = (event: FormEvent) => {
    event.preventDefault();
    void runSearch(searchQuery);
  };

  const handleCreate = async () => {
    if (!selectedArtist) return;
    const sy = startYear.trim() ? Number.parseInt(startYear.trim(), 10) : null;
    const ey = endYear.trim() ? Number.parseInt(endYear.trim(), 10) : null;
    const trimmedEvidence = evidenceSummary.trim();
    const created = await createMutation.run({
      relatedArtistId: selectedArtist.id,
      direction: relationshipType === "collaborates_with" ? "outgoing" : direction,
      relationshipType,
      startYear: Number.isFinite(sy) ? sy : null,
      endYear: Number.isFinite(ey) ? ey : null,
      ended: ended || ey !== null,
      verificationStatus: verifyOnCreate ? "verified" : "unverified",
      notes: notes.trim() || null,
      evidenceSourceKind: "admin",
      ...(trimmedEvidence ? { evidenceSummary: trimmedEvidence } : {}),
    });
    if (created) {
      notify({
        tone: "success",
        title: "Relationship saved",
        message: `${created.label} ${created.relatedArtistName}`,
      });
      setSelectedArtist(null);
      setSearchQuery("");
      setSearchResults([]);
      setHasSearched(false);
      setStartYear("");
      setEndYear("");
      setEnded(false);
      setNotes("");
      setEvidenceSummary("");
      resource.reload();
      onChanged?.();
    }
  };

  return (
    <>
      <Modal
        opened={searchOpen}
        onClose={() => setSearchOpen(false)}
        title="Search related Artist"
        size="lg"
      >
        <div className="stack-md">
          <form className="button-row" onSubmit={handleSearchSubmit}>
            <TextInput
              aria-label="Search related Artist"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.currentTarget.value)}
              placeholder="Enter Artist name (e.g. Sugarland)"
              style={{ flex: 1 }}
              autoFocus
            />
            <Button
              type="submit"
              variant="primary"
              icon={<IconSearch size={15} />}
              pending={searchMutation.pending}
              disabled={!searchQuery.trim()}
            >
              Search
            </Button>
          </form>

          {searchMutation.error ? <MutationError error={searchMutation.error} /> : null}

          {searchMutation.pending ? (
            <p className="muted-block">Searching catalog Artists…</p>
          ) : searchResults.length > 0 ? (
            <div className="stack-sm" style={{ maxHeight: 380, overflowY: "auto" }}>
              {searchResults.map((hit) => {
                const isSelected = selectedArtist?.id === hit.id;
                return (
                  <div
                    key={hit.id}
                    className="row-between"
                    style={{
                      padding: "0.6rem 0.75rem",
                      borderRadius: "var(--radius-sm, 6px)",
                      border: isSelected
                        ? "1px solid var(--accent-primary, var(--mantine-color-violet-6))"
                        : "1px solid var(--border-subtle, rgba(255,255,255,0.12))",
                    }}
                  >
                    <div className="stack-xs">
                      <strong>{hit.name}</strong>
                      <span className="mono small muted">{hit.id}</span>
                    </div>
                    <Button
                      compact
                      variant={isSelected ? "primary" : "secondary"}
                      onClick={() => {
                        setSelectedArtist(hit);
                        setSearchOpen(false);
                      }}
                    >
                      {isSelected ? "Selected" : "Select"}
                    </Button>
                  </div>
                );
              })}
            </div>
          ) : hasSearched ? (
            <p className="muted-block">
              No matching catalog Artists found for &ldquo;{searchQuery.trim()}&rdquo;.
            </p>
          ) : (
            <p className="muted-block">
              Enter an Artist name above and click Search to choose a related Artist.
            </p>
          )}
        </div>
      </Modal>

      <Panel title="Relationships" icon={<IconLink size={17} />}>
        {catalogDenied ? (
          <ForbiddenState capability="admin_catalog" retry={resource.reload} />
        ) : (
          <div className="stack-md">
            <AsyncBoundary
              status={resource.status}
              error={resource.error}
              data={resource.data}
              onRetry={resource.reload}
              forbiddenCapability="admin_catalog"
            >
              {resource.data ? (
                <DataTable
                  rows={resource.data.items}
                  columns={[
                    {
                      key: "label",
                      header: "Relationship",
                      render: (rel) => <strong>{rel.label}</strong>,
                    },
                    {
                      key: "related",
                      header: "Related Artist",
                      render: (rel) => (
                        <Link
                          to={`/library/artists/${rel.relatedArtistId}`}
                          className="row-strong"
                        >
                          {rel.relatedArtistName}
                        </Link>
                      ),
                    },
                    {
                      key: "period",
                      header: "Period",
                      render: (rel) => formatPeriod(rel),
                    },
                    {
                      key: "status",
                      header: "Verification",
                      render: (rel) => (
                        <StatusPill
                          tone={verificationTone(rel.verificationStatus)}
                          label={rel.verificationStatus}
                        />
                      ),
                    },
                    {
                      key: "provenance",
                      header: "Provenance",
                      render: (rel) => {
                        const first = rel.evidence?.[0];
                        return first ? (
                          <span className="cell-sub">
                            {first.sourceKind}: {first.evidenceSummary}
                          </span>
                        ) : (
                          "—"
                        );
                      },
                    },
                    {
                      key: "actions",
                      header: "Actions",
                      render: (rel) => (
                        <div className="button-row">
                          {rel.verificationStatus !== "verified" ? (
                            <Button
                              variant="secondary"
                              icon={<IconCheck size={14} />}
                              pending={updateMutation.pending}
                              onClick={async () => {
                                const res = await updateMutation.run({
                                  id: rel.id,
                                  patch: { verificationStatus: "verified" },
                                });
                                if (res) {
                                  notify({
                                    tone: "success",
                                    title: "Relationship verified",
                                    message: `${rel.label} ${rel.relatedArtistName}`,
                                  });
                                  resource.reload();
                                  onChanged?.();
                                }
                              }}
                            >
                              Verify
                            </Button>
                          ) : null}
                          {rel.verificationStatus !== "rejected" ? (
                            <Button
                              variant="ghost"
                              icon={<IconX size={14} />}
                              pending={updateMutation.pending}
                              onClick={async () => {
                                const res = await updateMutation.run({
                                  id: rel.id,
                                  patch: { verificationStatus: "rejected" },
                                });
                                if (res) {
                                  notify({
                                    tone: "info",
                                    title: "Relationship rejected",
                                    message: `${rel.label} ${rel.relatedArtistName}`,
                                  });
                                  resource.reload();
                                  onChanged?.();
                                }
                              }}
                            >
                              Reject
                            </Button>
                          ) : null}
                          <Button
                            variant="danger"
                            icon={<IconTrash size={14} />}
                            pending={deleteMutation.pending}
                            onClick={async () => {
                              const ok = await deleteMutation.run(rel.id);
                              if (ok !== null) {
                                notify({
                                  tone: "info",
                                  title: "Relationship removed",
                                  message:
                                    "Removed link only; neither Artist's releases, artwork, metadata, or listener state were modified.",
                                });
                                resource.reload();
                                onChanged?.();
                              }
                            }}
                          >
                            Remove
                          </Button>
                        </div>
                      ),
                    },
                  ]}
                  rowKey={(rel) => rel.id}
                  caption="Factual outgoing and incoming relationships for this canonical Artist"
                  minWidth={680}
                  empty={
                    <EmptyState title="No relationships yet">
                      Link distinct musical entities (for example, a solo Artist and
                      their band or backing band) without merging their identities.
                    </EmptyState>
                  }
                />
              ) : null}
            </AsyncBoundary>

            <div className="stack-sm">
              <h4 className="section-title">Add relationship</h4>
              <div className="form-grid">
                <div className="field">
                  <label htmlFor="rel-artist-search">Related Artist</label>
                  <div className="button-row">
                    <TextInput
                      id="rel-artist-search"
                      value={selectedArtist ? selectedArtist.name : searchQuery}
                      onChange={(e) => {
                        setSelectedArtist(null);
                        setSearchQuery(e.currentTarget.value);
                      }}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") {
                          e.preventDefault();
                          openSearchDialog();
                        }
                      }}
                      placeholder="e.g. Sugarland"
                      style={{ flex: 1 }}
                    />
                    <Button
                      variant="secondary"
                      icon={<IconSearch size={15} />}
                      onClick={openSearchDialog}
                    >
                      Search related Artist
                    </Button>
                    {selectedArtist ? (
                      <Button
                        compact
                        variant="ghost"
                        onClick={() => {
                          setSelectedArtist(null);
                          setSearchQuery("");
                        }}
                      >
                        Clear
                      </Button>
                    ) : null}
                  </div>
                  {selectedArtist ? (
                    <span className="small muted mono">
                      Selected: {selectedArtist.name} ({selectedArtist.id})
                    </span>
                  ) : null}
                </div>
                <div className="field">
                  <label htmlFor="rel-type">Relationship type</label>
                  <Select
                    id="rel-type"
                    value={relationshipType}
                    onChange={(val) => setRelationshipType(val ?? "member_of")}
                    data={RELATIONSHIP_TYPE_OPTIONS}
                  />
                </div>
                {relationshipType !== "collaborates_with" ? (
                  <div className="field">
                    <label htmlFor="rel-direction">Direction</label>
                    <Select
                      id="rel-direction"
                      value={direction}
                      onChange={(val) =>
                        setDirection(val === "incoming" ? "incoming" : "outgoing")
                      }
                      data={DIRECTION_OPTIONS}
                    />
                  </div>
                ) : null}
                <div className="field">
                  <label htmlFor="rel-start-year">Start year (optional)</label>
                  <TextInput
                    id="rel-start-year"
                    value={startYear}
                    onChange={(e) => setStartYear(e.currentTarget.value)}
                    placeholder="e.g. 2002"
                  />
                </div>
                <div className="field">
                  <label htmlFor="rel-end-year">End year (optional)</label>
                  <TextInput
                    id="rel-end-year"
                    value={endYear}
                    onChange={(e) => setEndYear(e.currentTarget.value)}
                    placeholder="e.g. 2012"
                  />
                </div>
                <div className="field">
                  <label htmlFor="rel-evidence">Evidence summary (optional)</label>
                  <TextInput
                    id="rel-evidence"
                    value={evidenceSummary}
                    onChange={(e) => setEvidenceSummary(e.currentTarget.value)}
                    placeholder="Optional source or note (e.g. Lead vocalist of Sugarland)"
                  />
                </div>
                <div className="field">
                  <label htmlFor="rel-notes">Notes (optional)</label>
                  <TextInput
                    id="rel-notes"
                    value={notes}
                    onChange={(e) => setNotes(e.currentTarget.value)}
                    placeholder="Optional editorial notes"
                  />
                </div>
              </div>
              <div className="button-row">
                <Checkbox
                  label="Former / ended"
                  checked={ended}
                  onChange={(e) => setEnded(e.currentTarget.checked)}
                />
                <Checkbox
                  label="Mark verified immediately"
                  checked={verifyOnCreate}
                  onChange={(e) => setVerifyOnCreate(e.currentTarget.checked)}
                />
              </div>
              {createMutation.error ? (
                <MutationError error={createMutation.error} />
              ) : null}
              {updateMutation.error ? (
                <MutationError error={updateMutation.error} />
              ) : null}
              {deleteMutation.error ? (
                <MutationError error={deleteMutation.error} />
              ) : null}
              <div className="button-row">
                <Button
                  variant="primary"
                  icon={<IconPlus size={15} />}
                  pending={createMutation.pending}
                  disabled={!selectedArtist}
                  onClick={handleCreate}
                >
                  Add relationship
                </Button>
              </div>
            </div>
          </div>
        )}
      </Panel>
    </>
  );
}
