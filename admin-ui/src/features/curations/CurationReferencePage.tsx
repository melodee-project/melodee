import { useState, type FormEvent } from "react";
import { Link, useNavigate, useParams } from "react-router";
import { TextInput } from "@mantine/core";
import {
  IconArrowLeft,
  IconGitMerge,
  IconGitPullRequest,
  IconLink,
} from "@tabler/icons-react";
import {
  confirmAdminCurationCandidate,
  getAdminCurationReference,
  mergeAdminCurationReferences,
  rejectAdminCurationCandidate,
  setAdminCurationPreference,
  splitAdminCurationReference,
} from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { usePageTitle } from "../../shared/usePageTitle";
import { PageHeader, Panel, StatusPill } from "../../design-system/layout";
import { AsyncBoundary, MutationError } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import { LinkCurationReleaseDialog } from "./LinkCurationReleaseDialog";

export function CurationReferencePage() {
  const { referenceId = "" } = useParams();
  const navigate = useNavigate();
  const referenceResource = useApiResource(
    (signal) => getAdminCurationReference(referenceId, signal),
    `curation-reference:${referenceId}`,
  );
  const reference = referenceResource.data;
  usePageTitle(reference ? `Curations · ${reference.title}` : "Curations · Reference");

  const preference = useMutation(setAdminCurationPreference);
  const merge = useMutation(async (targetReferenceId: string, reason: string) => {
    if (!reference) throw new Error("reference is not loaded");
    const target = await getAdminCurationReference(targetReferenceId);
    return mergeAdminCurationReferences(reference.id, {
      targetReferenceId: target.id,
      sourceRevision: reference.revision,
      targetRevision: target.revision,
      reason,
    });
  });
  const split = useMutation(splitAdminCurationReference);
  const candidateDecision = useMutation(
    async (candidateId: string, decision: "confirm" | "reject") => {
      if (!reference) throw new Error("reference is not loaded");
      return decision === "confirm"
        ? confirmAdminCurationCandidate(reference.id, { candidateId })
        : rejectAdminCurationCandidate(reference.id, {
            candidateId,
            reason: "Operator candidate review",
          });
    },
  );
  const [mergeTarget, setMergeTarget] = useState("");
  const [mergeReason, setMergeReason] = useState("");
  const [mergeId, setMergeId] = useState("");
  const [splitReason, setSplitReason] = useState("");
  const [ignoreConfirm, setIgnoreConfirm] = useState(false);
  const [linkOpen, setLinkOpen] = useState(false);

  const reload = () => referenceResource.reload();

  const setPreference = async (target: "neutral" | "wanted" | "ignored") => {
    if (!reference) return;
    const result = await preference.run(reference.id, {
      preference: target,
      expectedRevision: reference.preferenceRevision,
      reason: "Reference preference",
    });
    if (result) reload();
  };

  const submitMerge = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!reference) return;
    const result = await merge.run(
      mergeTarget.trim(),
      mergeReason.trim() || "Reviewed duplicate reference",
    );
    if (result?.targetReferenceId) {
      navigate(`/library/curations/references/${result.targetReferenceId}`);
    }
  };

  const submitSplit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!reference) return;
    const parsed = Number.parseInt(mergeId, 10);
    if (!Number.isFinite(parsed) || parsed <= 0) return;
    const result = await split.run(reference.id, {
      mergeId: parsed,
      reason: splitReason.trim() || "Reviewed post-merge split",
    });
    if (result) reload();
  };

  if (!reference) {
    return (
      <AsyncBoundary
        status={referenceResource.status}
        error={referenceResource.error}
        data={reference}
        onRetry={referenceResource.reload}
        forbiddenCapability="admin_catalog"
        loadingLabel="Loading reference"
      >
        <p>Loading reference.</p>
      </AsyncBoundary>
    );
  }

  return (
    <>
      <PageHeader
        eyebrow="Library · Curations · Reference"
        title={`${reference.artist} — ${reference.title}`}
        description={
          reference.year
            ? `${reference.year}${reference.releaseKind ? ` · ${reference.releaseKind}` : ""}${reference.disambiguation ? ` · ${reference.disambiguation}` : ""}`
            : "Original year unknown"
        }
        actions={
          <>
            <Button
              variant="primary"
              icon={<IconLink size={15} />}
              onClick={() => setLinkOpen(true)}
            >
              Link to catalog Release
            </Button>
            <LinkButton
              to="/library/curations/reviews"
              icon={<IconArrowLeft size={15} />}
            >
              Match review
            </LinkButton>
            {reference.releaseId ? (
              <LinkButton to={`/library/releases/${reference.releaseId}`}>
                Linked Release
              </LinkButton>
            ) : null}
          </>
        }
      />
      <AsyncBoundary
        status={referenceResource.status}
        error={referenceResource.error}
        data={reference}
        onRetry={referenceResource.reload}
        forbiddenCapability="admin_catalog"
        loadingLabel="Loading reference"
      >
        <div className="grid2">
          <Panel title="Reference identity">
            <div className="chips">
              <StatusPill
                tone={reference.verifiedMissing ? "warning" : "success"}
                label={
                  reference.verifiedMissing ? "Verified missing" : "Identity active"
                }
              />
              <span className="chip">{reference.preference}</span>
              {reference.linkState ? (
                <span className="chip">Link {reference.linkState}</span>
              ) : null}
              {reference.retired ? <span className="chip">Retired</span> : null}
            </div>
            <dl className="kv">
              <dt>Reference id</dt>
              <dd className="mono-value">{reference.id}</dd>
              <dt>Revision</dt>
              <dd>{reference.revision}</dd>
              <dt>Preference revision</dt>
              <dd>{reference.preferenceRevision}</dd>
              <dt>Memberships</dt>
              <dd>{reference.memberships.length}</dd>
            </dl>
            <div className="dialog-actions">
              <Button
                compact
                variant={reference.preference === "wanted" ? "primary" : "secondary"}
                pending={preference.pending}
                onClick={() => void setPreference("wanted")}
              >
                Wanted
              </Button>
              <Button
                compact
                pending={preference.pending}
                onClick={() => void setPreference("neutral")}
              >
                Neutral
              </Button>
              <Button
                compact
                variant="danger"
                pending={preference.pending}
                onClick={() => setIgnoreConfirm(true)}
              >
                Ignore
              </Button>
            </div>
            <MutationError error={preference.error} title="Preference not changed" />
          </Panel>
          <Panel title="Memberships">
            {reference.memberships.length === 0 ? (
              <p className="muted-block">No active Curation membership.</p>
            ) : (
              <div className="table-scroll">
                <table>
                  <caption>Curation memberships</caption>
                  <thead>
                    <tr>
                      <th>Curation</th>
                      <th>Position</th>
                      <th>Rank</th>
                      <th>Match</th>
                      <th>Collection</th>
                    </tr>
                  </thead>
                  <tbody>
                    {reference.memberships.map((membership) => (
                      <tr key={`${membership.curationId}-${membership.position}`}>
                        <td>
                          <Link to={`/library/curations/${membership.curationId}`}>
                            {membership.curationTitle}
                          </Link>
                        </td>
                        <td>{membership.position}</td>
                        <td>{membership.rank ? `#${membership.rank}` : "—"}</td>
                        <td>{membership.matchState}</td>
                        <td>{membership.status ?? "—"}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </Panel>
          <Panel title="Candidate Releases" icon={<IconGitPullRequest size={16} />}>
            <p className="muted-block">
              Discovery-only alias and relationship candidates never link automatically.
              Confirm the matching Release, reject the candidate, or use{" "}
              <strong>Link to catalog Release</strong> to pick any Release in the
              catalog.
            </p>
            <div className="dialog-actions" style={{ marginBottom: 12 }}>
              <Button
                compact
                variant="secondary"
                icon={<IconLink size={14} />}
                onClick={() => setLinkOpen(true)}
              >
                Link to catalog Release
              </Button>
            </div>
            {reference.candidates.length === 0 ? (
              <p className="muted-block">No discovery-only candidates.</p>
            ) : (
              <div className="table-scroll">
                <table>
                  <caption>Discovery-only candidate Releases</caption>
                  <thead>
                    <tr>
                      <th>Release</th>
                      <th>Artist</th>
                      <th>Year</th>
                      <th>Evidence</th>
                      <th />
                    </tr>
                  </thead>
                  <tbody>
                    {reference.candidates.map((candidate) => (
                      <tr key={candidate.releaseId}>
                        <td>{candidate.title}</td>
                        <td>{candidate.artist}</td>
                        <td>{candidate.year ?? "—"}</td>
                        <td>{candidate.reason}</td>
                        <td>
                          <div className="row-actions">
                            <Button
                              compact
                              variant="primary"
                              pending={candidateDecision.pending}
                              onClick={() =>
                                void candidateDecision
                                  .run(candidate.releaseId, "confirm")
                                  .then((result) => {
                                    if (result) reload();
                                  })
                              }
                            >
                              Confirm
                            </Button>
                            <Button
                              compact
                              variant="secondary"
                              pending={candidateDecision.pending}
                              onClick={() =>
                                void candidateDecision
                                  .run(candidate.releaseId, "reject")
                                  .then((result) => {
                                    if (result) reload();
                                  })
                              }
                            >
                              Reject
                            </Button>
                          </div>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
            <MutationError
              error={candidateDecision.error}
              title="Candidate not updated"
            />
          </Panel>
        </div>
        <div className="grid2">
          <Panel title="Merge this reference" icon={<IconGitMerge size={16} />}>
            <p className="muted-block">
              Merge keeps the source evidence, preferences and memberships, and records
              a durable redirect. The target is the surviving identity.
            </p>
            <form
              className="curation-reference-form"
              onSubmit={(event) => void submitMerge(event)}
            >
              <TextInput
                label="Target reference id"
                value={mergeTarget}
                onChange={(event) => setMergeTarget(event.currentTarget.value)}
                required
              />
              <TextInput
                label="Reason"
                value={mergeReason}
                onChange={(event) => setMergeReason(event.currentTarget.value)}
                placeholder="Same Release identity"
                required
              />
              <MutationError error={merge.error} title="References not merged" />
              <div className="dialog-actions">
                <Button type="submit" pending={merge.pending}>
                  Merge into target
                </Button>
              </div>
            </form>
          </Panel>
          <Panel title="Split a recorded merge" icon={<IconGitPullRequest size={16} />}>
            <p className="muted-block">
              A split is a reviewed reversal of one recorded merge. It restores the
              recorded allocation and cannot invent a new identity.
            </p>
            <form
              className="curation-reference-form"
              onSubmit={(event) => void submitSplit(event)}
            >
              <TextInput
                label="Merge id"
                value={mergeId}
                onChange={(event) => setMergeId(event.currentTarget.value)}
                required
              />
              <TextInput
                label="Reason"
                value={splitReason}
                onChange={(event) => setSplitReason(event.currentTarget.value)}
                placeholder="Prior merge was incorrect"
                required
              />
              <MutationError error={split.error} title="Reference merge not split" />
              <div className="dialog-actions">
                <Button type="submit" pending={split.pending}>
                  Split merge
                </Button>
              </div>
            </form>
          </Panel>
        </div>
      </AsyncBoundary>
      <ConfirmDialog
        opened={ignoreConfirm}
        title="Ignore this reference?"
        intro="Ignoring keeps the reference and its true missing count, but removes it from default acquisition queues. Reversing Ignore later requires a confirmation."
        entity={{
          label: "Reference",
          value: `${reference.artist} — ${reference.title}`,
        }}
        confirmLabel="Ignore reference"
        destructive
        pending={preference.pending}
        error={preference.error}
        onCancel={() => setIgnoreConfirm(false)}
        onConfirm={() => {
          void (async () => {
            await setPreference("ignored");
            setIgnoreConfirm(false);
          })();
        }}
      />
      <LinkCurationReleaseDialog
        opened={linkOpen}
        referenceId={reference.id}
        referenceArtist={reference.artist}
        referenceTitle={reference.title}
        referenceYear={reference.year}
        currentReleaseId={reference.releaseId}
        onClose={() => setLinkOpen(false)}
        onLinked={reload}
      />
    </>
  );
}
