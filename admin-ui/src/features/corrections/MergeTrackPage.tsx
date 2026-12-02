import { useState } from "react";
import { useSearchParams } from "react-router";
import { TextInput } from "@mantine/core";
import { IconAlertTriangle, IconArrowsExchange, IconCheck } from "@tabler/icons-react";
import { getTrack, mergeTrack } from "../../api/endpoints";
import type { MergeResult } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import {
  PageHeader,
  Panel,
  Notice,
  KeyValueList,
  SectionHeader,
} from "../../design-system/layout";
import { AsyncBoundary, MutationError } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

export function MergeTrackPage() {
  usePageTitle("Merge canonical Tracks");
  const [params] = useSearchParams();
  const sourceId = params.get("source") ?? "";
  const capabilities = useCapabilities();
  const catalogDenied = capabilities.check("admin_catalog") === "denied";
  const source = useApiResource(
    (signal) => getTrack(sourceId, signal),
    `merge-source:${sourceId}`,
    {
      enabled: Boolean(sourceId),
    },
  );
  const [targetInput, setTargetInput] = useState("");
  const [verifiedTargetId, setVerifiedTargetId] = useState<string | null>(null);
  const target = useApiResource(
    (signal) => getTrack(verifiedTargetId ?? "", signal),
    `merge-target:${verifiedTargetId ?? "none"}`,
    { enabled: Boolean(verifiedTargetId) },
  );
  const [reason, setReason] = useState("");
  const [phrase, setPhrase] = useState("");
  const [attempted, setAttempted] = useState(false);
  const [result, setResult] = useState<MergeResult | null>(null);
  const mutation = useMutation((input: { target: string; reason: string }) =>
    mergeTrack(sourceId, input.target, input.reason),
  );
  const { notify } = useToast();
  const requiredPhrase = source.data ? `MERGE ${source.data.id.slice(0, 8)}` : "";
  const invalid =
    !source.data ||
    !target.data ||
    target.data.id === source.data.id ||
    reason.trim().length < 3 ||
    phrase !== requiredPhrase;

  if (!sourceId) {
    return (
      <>
        <PageHeader
          title="Merge canonical Tracks"
          description="Consolidate one duplicate into a retained Track."
        />
        <Notice tone="warning" title="A source Track is required">
          Open this workflow from a Track detail or the Merge action with{" "}
          <span className="mono">?source=&lt;trackId&gt;</span>. No blind batch merge is
          offered.
        </Notice>
        <LinkButton to="/library/tracks">Browse Tracks</LinkButton>
      </>
    );
  }

  return (
    <>
      <PageHeader
        title="Merge canonical Tracks"
        description="Consolidate one duplicate into a retained Track. The server returns an audited merge journal; favorites, memberships, assets and listener references are preserved."
        actions={
          <LinkButton to={`/library/tracks/${sourceId}`}>
            Back to source Track
          </LinkButton>
        }
      />

      {catalogDenied ? (
        <Notice tone="warning" title="Merge is restricted">
          The server reports that this account lacks{" "}
          <span className="mono">admin_catalog</span>. The form is read-only and
          submission is disabled.
        </Notice>
      ) : null}

      <div className="split">
        <div className="stack">
          <Panel title="Source Track" icon={<IconArrowsExchange size={17} />}>
            <AsyncBoundary
              status={source.status}
              error={source.error}
              data={source.data}
              onRetry={source.reload}
            >
              {source.data ? (
                <KeyValueList
                  items={[
                    { term: "Title", value: <strong>{source.data.title}</strong> },
                    {
                      term: "Track id",
                      value: <span className="mono-block">{source.data.id}</span>,
                    },
                    {
                      term: "Duration",
                      value: `${Math.round((source.data.durationMs ?? 0) / 1000)} s`,
                    },
                    {
                      term: "Genres",
                      value: source.data.genres.join(", ") || "None returned",
                    },
                  ]}
                />
              ) : null}
            </AsyncBoundary>
            <p className="muted-block" style={{ marginTop: 10 }}>
              The source Track is the duplicate that will be consolidated into the
              retained target.
            </p>
          </Panel>

          <Panel title="Target Track" icon={<IconCheck size={17} />}>
            <div className="inline-fields">
              <div className="field">
                <label htmlFor="merge-target">Target Track id</label>
                <TextInput
                  id="merge-target"
                  value={targetInput}
                  onChange={(event) => {
                    setTargetInput(event.currentTarget.value);
                    setVerifiedTargetId(null);
                  }}
                  placeholder="Paste a canonical Track UUID"
                  maxLength={36}
                  disabled={catalogDenied}
                  aria-invalid={attempted && !UUID.test(targetInput) ? true : undefined}
                />
                <small>
                  The target identity is verified with a read before any confirmation.
                </small>
              </div>
              <Button
                onClick={() =>
                  setVerifiedTargetId(
                    UUID.test(targetInput.trim()) ? targetInput.trim() : null,
                  )
                }
                disabled={!UUID.test(targetInput.trim()) || catalogDenied}
              >
                Verify target
              </Button>
            </div>
            {verifiedTargetId ? (
              <AsyncBoundary
                status={target.status}
                error={target.error}
                data={target.data}
                onRetry={target.reload}
              >
                {target.data ? (
                  <>
                    <div className="dialog-entity" style={{ marginTop: 12 }}>
                      <strong>{target.data.title}</strong>
                      <span className="mono-block">{target.data.id}</span>
                    </div>
                    {source.data && target.data.id === source.data.id ? (
                      <Notice tone="danger" title="Source and target must differ">
                        A Track cannot be merged into itself.
                      </Notice>
                    ) : null}
                  </>
                ) : null}
              </AsyncBoundary>
            ) : (
              <p className="muted-block" style={{ marginTop: 8 }}>
                Enter and verify a target before confirmation.
              </p>
            )}
          </Panel>

          <Panel title="Confirmation" icon={<IconAlertTriangle size={17} />}>
            <div className="field">
              <label htmlFor="merge-reason">
                Reason <span className="field-required">*</span>
              </label>
              <TextInput
                id="merge-reason"
                value={reason}
                onChange={(event) => setReason(event.currentTarget.value)}
                maxLength={500}
                disabled={catalogDenied}
                aria-required="true"
                aria-invalid={attempted && reason.trim().length < 3 ? true : undefined}
              />
              <small>
                Required and recorded in the merge journal; 3–500 characters.
              </small>
            </div>
            <div className="field">
              <label htmlFor="merge-phrase">
                Type <span className="mono">{requiredPhrase || "MERGE …"}</span> to
                confirm
              </label>
              <TextInput
                id="merge-phrase"
                value={phrase}
                onChange={(event) => setPhrase(event.currentTarget.value)}
                disabled={catalogDenied}
                autoComplete="off"
                spellCheck={false}
                aria-required="true"
                aria-invalid={attempted && phrase !== requiredPhrase ? true : undefined}
              />
              <small>This typed phrase is not sent to the API.</small>
            </div>
            {mutation.error ? (
              <MutationError
                error={mutation.error}
                onReRead={() => {
                  source.reload();
                  target.reload();
                }}
              />
            ) : null}
            <div className="button-row" style={{ marginTop: 8 }}>
              <Button
                variant="danger"
                icon={<IconArrowsExchange size={15} />}
                pending={mutation.pending}
                disabled={catalogDenied}
                onClick={async () => {
                  setAttempted(true);
                  if (invalid || !target.data) return;
                  const value = await mutation.run({
                    target: target.data.id,
                    reason: reason.trim(),
                  });
                  if (value) {
                    setResult(value);
                    notify({
                      tone: "success",
                      title: "Tracks merged",
                      message: `Merge journal ${value.mergeId}.`,
                    });
                  }
                }}
              >
                Merge source into target
              </Button>
            </div>
          </Panel>
        </div>

        <div className="stack">
          {result ? (
            <Panel title="Merge result" icon={<IconCheck size={17} />}>
              <KeyValueList
                items={[
                  {
                    term: "Merge journal",
                    value: <span className="mono-block">{result.mergeId}</span>,
                  },
                  {
                    term: "From",
                    value: <span className="mono-block">{result.from}</span>,
                  },
                  {
                    term: "To",
                    value: <span className="mono-block">{result.to}</span>,
                  },
                  { term: "Memberships", value: result.memberships },
                  { term: "Assets", value: result.assets },
                  { term: "Credits", value: result.credits },
                  { term: "Favorites", value: result.favorites },
                  { term: "Listener events", value: result.events },
                ]}
              />
              <div className="button-row" style={{ marginTop: 12 }}>
                <LinkButton to={`/library/tracks/${result.to}`} variant="primary">
                  Open retained Track
                </LinkButton>
                <LinkButton to={`/corrections/split?mergeId=${result.mergeId}`}>
                  Use merge journal to split
                </LinkButton>
              </div>
            </Panel>
          ) : null}
          <Panel title="What the server controls">
            <SectionHeader
              title="No client-side merge preview"
              hint="The server returns affected counts after commit"
            />
            <p className="muted-block">
              The pinned contract has no merge dry-run endpoint. This form verifies the
              target identity and requires explicit confirmation; it does not predict
              affected rows or claim success before the server response.
            </p>
            <p className="muted-block">
              Recordings are never merged merely because titles match. The merge is an
              explicit editorial action with provenance.
            </p>
          </Panel>
        </div>
      </div>
    </>
  );
}
