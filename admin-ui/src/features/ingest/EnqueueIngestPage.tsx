import { useState } from "react";
import { useLocation, useNavigate } from "react-router";
import { NumberInput, Select, TextInput } from "@mantine/core";
import { IconUpload } from "@tabler/icons-react";
import { enqueueIngest, listStorageVolumes } from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import { PageHeader, Panel, Notice, KeyValueList } from "../../design-system/layout";
import { ForbiddenState, MutationError } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";
import { ARTIST_KINDS } from "../../shared/status";
import { humanizeToken as humanize } from "../../shared/format";

function pathError(value: string): string | null {
  if (!value.trim())
    return "A source path relative to the selected volume is required.";
  if (value.length > 1000) return "The source path exceeds 1,000 characters.";
  if (value.startsWith("/") || value.includes("\\"))
    return "Use a relative path without backslashes.";
  if (/[\p{Cc}]/u.test(value)) return "Control characters are not accepted.";
  if (value.split("/").some((segment) => segment === ".." || segment === "."))
    return "Traversal segments are not accepted.";
  return null;
}

export function EnqueueIngestPage() {
  usePageTitle("Queue Inbound Ingestion");
  const navigate = useNavigate();
  const location = useLocation();
  const prefill =
    (location.state as { volume?: string; sourcePath?: string } | null) ?? {};
  const capabilities = useCapabilities();
  const jobsDenied = capabilities.check("admin_jobs") === "denied";
  const storageDenied = capabilities.check("admin_storage") === "denied";
  const volumes = useApiResource(
    (signal) => listStorageVolumes(signal),
    "enqueue-volumes",
  );
  const [volume, setVolume] = useState<string | null>(prefill.volume ?? null);
  const [sourcePath, setSourcePath] = useState(prefill.sourcePath ?? "");
  const [generation, setGeneration] = useState(1);
  const [currentYear, setCurrentYear] = useState(new Date().getFullYear());
  const [mainArtistKind, setMainArtistKind] = useState<string>("person");
  const [creditKind, setCreditKind] = useState<string>("person");
  const [attempted, setAttempted] = useState(false);
  const mutation = useMutation(enqueueIngest);
  const { notify } = useToast();
  const selectedVolume = volume ?? volumes.data?.[0]?.id ?? "";
  const sourceError = pathError(sourcePath);
  const invalid =
    !selectedVolume || Boolean(sourceError) || generation < 0 || currentYear < 1;

  return (
    <>
      <PageHeader
        title="Queue Inbound Ingestion"
        description="Choose a server-side inbound source and queue an ingestion job. Enqueueing returns a job id; it does not mean the media was ingested."
        actions={
          <>
            <LinkButton to="/ingest/inbound">Browse inbound</LinkButton>
            <LinkButton to="/operations/jobs">Jobs</LinkButton>
          </>
        }
      />
      {jobsDenied ? (
        <ForbiddenState capability="admin_jobs" retry={volumes.reload} />
      ) : (
        <div className="split">
          <div className="stack">
            <Panel title="Ingestion source" icon={<IconUpload size={17} />}>
              <div className="form-grid">
                <div className="field">
                  <label htmlFor="ingest-volume">
                    Storage volume <span className="field-required">*</span>
                  </label>
                  <Select
                    id="ingest-volume"
                    data={(volumes.data ?? []).map((item) => ({
                      value: item.id,
                      label: `${item.name} · ${item.status}`,
                    }))}
                    value={selectedVolume || null}
                    onChange={setVolume}
                    placeholder="Select an inbound volume"
                    disabled={
                      storageDenied || volumes.status !== "ready" || !selectedVolume
                    }
                  />
                  <small>
                    Only configured server volumes are selectable. No local file upload
                    is performed.
                  </small>
                </div>
                <div className="field">
                  <label htmlFor="ingest-source">
                    Source path <span className="field-required">*</span>
                  </label>
                  <TextInput
                    id="ingest-source"
                    value={sourcePath}
                    onChange={(event) => setSourcePath(event.currentTarget.value)}
                    placeholder="e.g. new-releases/album"
                    aria-required="true"
                    aria-invalid={attempted && Boolean(sourceError) ? true : undefined}
                    disabled={storageDenied}
                  />
                  {attempted && sourceError ? (
                    <span className="field-error" role="alert">
                      {sourceError}
                    </span>
                  ) : (
                    <small>
                      Relative path inside the selected volume; absolute paths and
                      traversal are rejected.
                    </small>
                  )}
                </div>
                <div className="field">
                  <label htmlFor="ingest-generation">
                    Generation <span className="field-required">*</span>
                  </label>
                  <NumberInput
                    id="ingest-generation"
                    value={generation}
                    min={0}
                    max={1_000_000}
                    onChange={(value) => setGeneration(Number(value) || 0)}
                    disabled={storageDenied}
                  />
                  <small>
                    Source generation counter supplied to the ingestion operation.
                  </small>
                </div>
                <div className="field">
                  <label htmlFor="ingest-year">
                    Current year <span className="field-required">*</span>
                  </label>
                  <NumberInput
                    id="ingest-year"
                    value={currentYear}
                    min={1}
                    max={9999}
                    onChange={(value) => setCurrentYear(Number(value) || 0)}
                    disabled={storageDenied}
                  />
                  <small>
                    Passed to the ingestion policy; it is not a fabricated release year.
                  </small>
                </div>
                <div className="field">
                  <label htmlFor="ingest-main-kind">
                    Main artist kind <span className="field-required">*</span>
                  </label>
                  <Select
                    id="ingest-main-kind"
                    data={ARTIST_KINDS.map((value) => ({
                      value,
                      label: humanize(value),
                    }))}
                    value={mainArtistKind}
                    onChange={(value) => setMainArtistKind(value ?? "person")}
                    allowDeselect={false}
                    disabled={storageDenied}
                  />
                </div>
                <div className="field">
                  <label htmlFor="ingest-credit-kind">
                    Credit kind <span className="field-required">*</span>
                  </label>
                  <Select
                    id="ingest-credit-kind"
                    data={ARTIST_KINDS.map((value) => ({
                      value,
                      label: humanize(value),
                    }))}
                    value={creditKind}
                    onChange={(value) => setCreditKind(value ?? "person")}
                    allowDeselect={false}
                    disabled={storageDenied}
                  />
                </div>
              </div>
              {mutation.error ? <MutationError error={mutation.error} /> : null}
              <div className="button-row" style={{ marginTop: 8 }}>
                <Button
                  variant="primary"
                  icon={<IconUpload size={15} />}
                  pending={mutation.pending}
                  disabled={
                    storageDenied || volumes.status !== "ready" || !selectedVolume
                  }
                  onClick={async () => {
                    setAttempted(true);
                    if (invalid || !selectedVolume) return;
                    const result = await mutation.run({
                      volume: selectedVolume,
                      sourcePath: sourcePath.trim(),
                      generation,
                      currentYear,
                      mainArtistKind,
                      creditKind,
                    });
                    if (result) {
                      notify({
                        tone: "success",
                        title: "Ingestion queued",
                        message: `Job ${result.jobId} is ${result.state}. Queueing is not completion.`,
                      });
                      navigate(`/operations/jobs/${result.jobId}`);
                    }
                  }}
                >
                  Queue ingestion
                </Button>
                <LinkButton to="/ingest/inbound">Choose a source directory</LinkButton>
              </div>
            </Panel>
          </div>
          <div className="stack">
            <Panel title="Contract fields">
              <p className="muted-block">
                The request requires exactly <span className="mono">volume</span>,{" "}
                <span className="mono">sourcePath</span>,{" "}
                <span className="mono">generation</span>,{" "}
                <span className="mono">currentYear</span>,{" "}
                <span className="mono">mainArtistKind</span> and{" "}
                <span className="mono">creditKind</span>. No additional encoding or
                arbitrary metadata option is sent.
              </p>
              <KeyValueList
                items={[
                  {
                    term: "Artist kinds",
                    value: ARTIST_KINDS.map(humanize).join(", "),
                  },
                  { term: "Volume selected", value: selectedVolume || "None" },
                  { term: "Source path", value: sourcePath || "Not entered" },
                ]}
              />
            </Panel>
            <Notice tone="info" title="Queue, not completion">
              A successful enqueue returns a durable job id and state. The UI navigates
              to the job and never claims that ingestion, normalization or publication
              completed.
            </Notice>
          </div>
        </div>
      )}
      {!jobsDenied && storageDenied ? (
        <Notice tone="warning" title="Storage browsing is restricted">
          The server reports that this account lacks admin_storage; the volume list may
          be unavailable, so the form is disabled.
        </Notice>
      ) : null}
      {volumes.status === "ready" && (volumes.data?.length ?? 0) === 0 ? (
        <Notice tone="warning" title="No inbound volumes">
          No configured volume is available. Creating or mounting a volume is an
          out-of-band operation not provided by this UI.
        </Notice>
      ) : null}
    </>
  );
}
