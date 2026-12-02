import { useState } from "react";
import { useParams } from "react-router";
import { Select, TextInput } from "@mantine/core";
import { IconCheck, IconRefresh, IconShieldCheck } from "@tabler/icons-react";
import { getReview, resolveReview } from "../../api/endpoints";
import type { ReviewDetail } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import {
  PageHeader,
  Panel,
  KeyValueList,
  Notice,
  StatusPill,
} from "../../design-system/layout";
import {
  AsyncBoundary,
  ForbiddenState,
  MutationError,
} from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button, LinkButton } from "../../design-system/Button";
import { JsonPreview } from "../../design-system/Disclosure";
import { formatDateTime, humanizeToken } from "../../shared/format";
import { reviewStatus } from "../../shared/status";
import type { ReviewDecision } from "../../api/types";

const DECISION_COLUMNS: ReadonlyArray<Column<ReviewDecision>> = [
  {
    key: "actor",
    header: "Actor",
    render: (decision) => <span className="mono">{decision.actor}</span>,
  },
  {
    key: "action",
    header: "Action",
    render: (decision) => humanizeToken(decision.action),
  },
  { key: "detail", header: "Detail", render: (decision) => decision.detail },
  { key: "at", header: "At", render: (decision) => formatDateTime(decision.atMs) },
];

function ResolutionForm({
  review,
  onSaved,
}: {
  review: ReviewDetail;
  onSaved: () => void;
}) {
  const canResolve =
    review.availableActions.includes("resolve") ||
    review.availableActions.includes("resolved");
  const canReject =
    review.availableActions.includes("reject") ||
    review.availableActions.includes("rejected");
  const available = [
    ...(canResolve ? [{ state: "resolved" as const, label: "Resolve" }] : []),
    ...(canReject ? [{ state: "rejected" as const, label: "Reject" }] : []),
  ];
  const [state, setState] = useState<"resolved" | "rejected">(
    canResolve ? "resolved" : "rejected",
  );
  const [note, setNote] = useState("");
  const [attempted, setAttempted] = useState(false);
  const mutation = useMutation(
    (input: { state: "resolved" | "rejected"; note: string }) =>
      resolveReview(review.id, input.state, input.note),
  );
  const { notify } = useToast();

  if (review.state !== "open" || available.length === 0) {
    return (
      <Notice tone="info" title="No resolution action is available">
        The server reports this review as <span className="mono">{review.state}</span>{" "}
        with no available resolution action. A second resolution is not offered.
      </Notice>
    );
  }

  return (
    <div className="stack-sm">
      <div className="form-grid">
        <div className="field">
          <label htmlFor="resolution-state">
            Resolution <span className="field-required">*</span>
          </label>
          <Select
            id="resolution-state"
            data={available.map((option) => ({
              value: option.state,
              label: option.label,
            }))}
            value={state}
            onChange={(value) =>
              setState(value === "rejected" ? "rejected" : "resolved")
            }
            allowDeselect={false}
          />
          <small>Only server-published available actions are offered.</small>
        </div>
        <div className="field">
          <label htmlFor="resolution-note">
            Resolution note <span className="field-required">*</span>
          </label>
          <TextInput
            id="resolution-note"
            value={note}
            onChange={(event) => setNote(event.currentTarget.value)}
            maxLength={1000}
            aria-required="true"
            aria-invalid={attempted && note.trim().length < 3 ? true : undefined}
          />
          <small>
            Recorded with the decision in the server audit event; 3–1,000 characters.
          </small>
        </div>
      </div>
      {mutation.error ? (
        <MutationError error={mutation.error} onReRead={onSaved} />
      ) : null}
      <div className="button-row">
        <Button
          variant={state === "rejected" ? "danger" : "primary"}
          icon={<IconCheck size={15} />}
          pending={mutation.pending}
          onClick={async () => {
            setAttempted(true);
            if (note.trim().length < 3) return;
            const result = await mutation.run({ state, note: note.trim() });
            if (result !== null) {
              notify({
                tone: "success",
                title: `Review ${state}`,
                message: "The server confirmed the resolution.",
              });
              setNote("");
              setAttempted(false);
              onSaved();
            }
          }}
        >
          {state === "rejected" ? "Reject review" : "Resolve review"}
        </Button>
        <span className="form-note">
          No bulk resolution is supported. Each case requires its own decision.
        </span>
      </div>
    </div>
  );
}

export function ReviewDetailPage() {
  const { reviewId = "" } = useParams();
  usePageTitle("Review detail");
  const capabilities = useCapabilities();
  const catalogDenied = capabilities.check("admin_catalog") === "denied";
  const review = useApiResource(
    (signal) => getReview(reviewId, signal),
    `review:${reviewId}`,
  );
  const status = review.data ? reviewStatus(review.data.state) : null;

  return (
    <>
      <PageHeader
        title={review.data?.subject ?? "Review detail"}
        eyebrow="Ingestion review"
        description={<span className="mono">{reviewId}</span>}
        actions={
          <>
            <LinkButton to="/corrections/reviews">Back to Reviews</LinkButton>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={review.reload}
              pending={review.refreshing}
            >
              Refresh
            </Button>
          </>
        }
      />
      <AsyncBoundary
        status={review.status}
        error={review.error}
        data={review.data}
        onRetry={review.reload}
        forbiddenCapability="admin_catalog"
        stale={review.stale}
        updatedAt={review.updatedAt}
      >
        {review.data ? (
          <div className="split">
            <div className="stack">
              <Panel title="Review evidence" icon={<IconShieldCheck size={17} />}>
                <KeyValueList
                  items={[
                    {
                      term: "State",
                      value: status ? <StatusPill {...status} /> : review.data.state,
                    },
                    {
                      term: "Operation",
                      value: (
                        <span className="mono-block">{review.data.operationId}</span>
                      ),
                    },
                    {
                      term: "Operation kind",
                      value: humanizeToken(review.data.operationKind),
                    },
                    { term: "Namespace", value: review.data.namespace },
                    {
                      term: "Reason code",
                      value: <span className="mono">{review.data.reasonCode}</span>,
                    },
                    { term: "Generation", value: review.data.generation },
                    {
                      term: "Source path",
                      value: review.data.sourcePath ? (
                        <span className="mono-block">{review.data.sourcePath}</span>
                      ) : (
                        "Not returned"
                      ),
                    },
                    {
                      term: "Discovered",
                      value: formatDateTime(review.data.discoveredAtMs),
                    },
                    { term: "Created", value: formatDateTime(review.data.createdAtMs) },
                    {
                      term: "Resolved",
                      value: review.data.resolvedAtMs
                        ? formatDateTime(review.data.resolvedAtMs)
                        : "Not resolved",
                    },
                    {
                      term: "Resolution note",
                      value: review.data.resolutionNote ?? "—",
                    },
                  ]}
                />
              </Panel>

              <Panel
                title="Factual evidence"
                icon={<IconShieldCheck size={17} />}
                flush
              >
                {review.data.evidence.length === 0 ? (
                  <div className="empty">No evidence items were returned.</div>
                ) : (
                  <div className="stack-sm">
                    {review.data.evidence.map((evidence, index) => (
                      <div className="listrow" key={`${evidence.kind}-${index}`}>
                        <div className="grow">
                          <strong>{humanizeToken(evidence.kind)}</strong>
                          <p className="selectable">{evidence.summary}</p>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </Panel>

              <Panel title="Candidate evidence" icon={<IconShieldCheck size={17} />}>
                {!review.data.candidateEvidenceAvailable ? (
                  <p className="muted-block">
                    The review record reports that no candidate evidence is stored.
                    Candidate arrays are empty rather than fabricated.
                  </p>
                ) : (
                  <div className="stack">
                    {review.data.candidateArtists.length > 0 ? (
                      <JsonPreview
                        value={review.data.candidateArtists}
                        title="Candidate Artists"
                        maxChars={8000}
                      />
                    ) : null}
                    {review.data.candidateReleases.length > 0 ? (
                      <JsonPreview
                        value={review.data.candidateReleases}
                        title="Candidate Releases"
                        maxChars={8000}
                      />
                    ) : null}
                    {review.data.candidateTracks.length > 0 ? (
                      <JsonPreview
                        value={review.data.candidateTracks}
                        title="Candidate Tracks"
                        maxChars={8000}
                      />
                    ) : null}
                  </div>
                )}
                <p className="muted-block">
                  Candidate arrays are generic objects in the pinned schema. They are
                  displayed as received, not interpreted as identity proof.
                </p>
              </Panel>

              <Panel
                title="Previous decisions"
                icon={<IconShieldCheck size={17} />}
                flush
              >
                <DataTable
                  rows={review.data.previousDecisions}
                  columns={DECISION_COLUMNS}
                  rowKey={(decision) =>
                    `${decision.atMs}-${decision.actor}-${decision.action}`
                  }
                  caption="Prior review decisions"
                  minWidth={640}
                  empty={
                    <div className="empty">No previous decisions were returned.</div>
                  }
                />
              </Panel>
            </div>

            <div className="stack">
              <Panel title="Resolve this review" icon={<IconCheck size={17} />}>
                {catalogDenied ? (
                  <ForbiddenState capability="admin_catalog" retry={review.reload} />
                ) : (
                  <ResolutionForm review={review.data} onSaved={review.reload} />
                )}
              </Panel>
              <Panel title="Available actions" icon={<IconShieldCheck size={17} />}>
                {review.data.availableActions.length === 0 ? (
                  <p className="muted-block">
                    No actions are currently available for this review.
                  </p>
                ) : (
                  <ul style={{ margin: 0, paddingLeft: 18 }} className="small">
                    {review.data.availableActions.map((action) => (
                      <li key={action}>{humanizeToken(action)}</li>
                    ))}
                  </ul>
                )}
                <p className="muted-block" style={{ marginTop: 8 }}>
                  An accept decision does not automatically mutate unrelated catalog
                  records. Match decisions are recorded at the explicit Artist scope
                  from the Artist detail screen.
                </p>
              </Panel>
              <Panel title="Related">
                <div className="stack-sm">
                  <LinkButton to="/corrections/merge">Merge Track</LinkButton>
                  <LinkButton to="/corrections/transfer">
                    Correction transfer
                  </LinkButton>
                  <LinkButton to="/reports/quality">Quality report</LinkButton>
                </div>
              </Panel>
            </div>
          </div>
        ) : null}
      </AsyncBoundary>
    </>
  );
}
