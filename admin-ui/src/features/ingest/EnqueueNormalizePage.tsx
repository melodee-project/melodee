import { useState } from "react";
import { useNavigate } from "react-router";
import { Select, TextInput } from "@mantine/core";
import { IconRefresh } from "@tabler/icons-react";
import { enqueueNormalize, listStorageVolumes } from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import { PageHeader, Panel, Notice, KeyValueList } from "../../design-system/layout";
import { ForbiddenState, MutationError } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";

function pathError(value: string, label: string): string | null {
  if (!value.trim()) return `${label} is required.`;
  if (value.length > 1000) return `${label} exceeds 1,000 characters.`;
  if (value.startsWith("/") || value.includes("\\"))
    return `${label} must be a relative path.`;
  if (/[\p{Cc}]/u.test(value)) return `${label} contains control characters.`;
  if (value.split("/").some((segment) => segment === ".." || segment === "."))
    return `${label} contains a traversal segment.`;
  return null;
}

export function EnqueueNormalizePage() {
  usePageTitle("Queue Audio Normalization");
  const navigate = useNavigate();
  const capabilities = useCapabilities();
  const jobsDenied = capabilities.check("admin_jobs") === "denied";
  const storageDenied = capabilities.check("admin_storage") === "denied";
  const volumes = useApiResource(
    (signal) => listStorageVolumes(signal),
    "normalize-volumes",
  );
  const [volume, setVolume] = useState<string | null>(null);
  const [sourcePath, setSourcePath] = useState("");
  const [outputPath, setOutputPath] = useState("");
  const [attempted, setAttempted] = useState(false);
  const mutation = useMutation(enqueueNormalize);
  const { notify } = useToast();
  const selectedVolume = volume ?? volumes.data?.[0]?.id ?? "";
  const sourceError = pathError(sourcePath, "Source path");
  const outputError = pathError(outputPath, "Output path");

  return (
    <>
      <PageHeader
        title="Queue Audio Normalization"
        description="Normalize a staged audio source using the server media policy. The UI does not offer arbitrary encoding settings."
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={volumes.reload}
              pending={volumes.refreshing}
            >
              Refresh volumes
            </Button>
            <LinkButton to="/operations/jobs">Jobs</LinkButton>
          </>
        }
      />
      {jobsDenied ? (
        <ForbiddenState capability="admin_jobs" retry={volumes.reload} />
      ) : (
        <div className="split">
          <Panel title="Normalization source" icon={<IconRefresh size={17} />}>
            <div className="form-grid">
              <div className="field">
                <label htmlFor="normalize-volume">
                  Storage volume <span className="field-required">*</span>
                </label>
                <Select
                  id="normalize-volume"
                  data={(volumes.data ?? []).map((item) => ({
                    value: item.id,
                    label: `${item.name} · ${item.status}`,
                  }))}
                  value={selectedVolume || null}
                  onChange={setVolume}
                  placeholder="Select a volume"
                  disabled={
                    storageDenied || volumes.status !== "ready" || !selectedVolume
                  }
                />
              </div>
              <div className="field">
                <label htmlFor="normalize-source">
                  Source path <span className="field-required">*</span>
                </label>
                <TextInput
                  id="normalize-source"
                  value={sourcePath}
                  onChange={(event) => setSourcePath(event.currentTarget.value)}
                  placeholder="e.g. staging/album/track.flac"
                  aria-required="true"
                  aria-invalid={attempted && Boolean(sourceError) ? true : undefined}
                  disabled={storageDenied}
                />
                {attempted && sourceError ? (
                  <span className="field-error" role="alert">
                    {sourceError}
                  </span>
                ) : null}
              </div>
              <div className="field" style={{ gridColumn: "1 / -1" }}>
                <label htmlFor="normalize-output">
                  Output path <span className="field-required">*</span>
                </label>
                <TextInput
                  id="normalize-output"
                  value={outputPath}
                  onChange={(event) => setOutputPath(event.currentTarget.value)}
                  placeholder="e.g. staging/normalized/track.flac"
                  aria-required="true"
                  aria-invalid={attempted && Boolean(outputError) ? true : undefined}
                  disabled={storageDenied}
                />
                {attempted && outputError ? (
                  <span className="field-error" role="alert">
                    {outputError}
                  </span>
                ) : null}
                <small>
                  Both paths are relative server references. The browser never writes a
                  file.
                </small>
              </div>
            </div>
            {mutation.error ? <MutationError error={mutation.error} /> : null}
            {attempted && (sourceError || outputError) ? (
              <Notice tone="warning" title="Paths are not valid">
                Correct the relative paths. No request was sent.
              </Notice>
            ) : null}
            <div className="button-row" style={{ marginTop: 8 }}>
              <Button
                variant="primary"
                pending={mutation.pending}
                disabled={
                  storageDenied || volumes.status !== "ready" || !selectedVolume
                }
                onClick={async () => {
                  setAttempted(true);
                  if (!selectedVolume || sourceError || outputError) return;
                  const result = await mutation.run({
                    volume: selectedVolume,
                    sourcePath: sourcePath.trim(),
                    outputPath: outputPath.trim(),
                  });
                  if (result) {
                    notify({
                      tone: "success",
                      title: "Normalization queued",
                      message: `Job ${result.jobId} is ${result.state}. Queueing is not completion.`,
                    });
                    navigate(`/operations/jobs/${result.jobId}`);
                  }
                }}
              >
                Queue normalization
              </Button>
            </div>
          </Panel>
          <div className="stack">
            <Panel title="Media policy">
              <p className="muted-block">
                The server applies the approved media policy (preserve existing MP3;
                otherwise normalize to the configured policy). This form sends only
                volume, sourcePath and outputPath. No codec, bitrate, loudness or filter
                option is invented.
              </p>
              <KeyValueList
                items={[
                  { term: "Selected volume", value: selectedVolume || "None" },
                  { term: "Source", value: sourcePath || "Not entered" },
                  { term: "Output", value: outputPath || "Not entered" },
                ]}
              />
            </Panel>
            <Notice tone="info" title="Queue, not completion">
              A successful enqueue returns a durable job id. Normalization, verification
              and publication remain server-side job work.
            </Notice>
          </div>
        </div>
      )}
      {!jobsDenied && storageDenied ? (
        <Notice tone="warning" title="Storage is restricted">
          The server reports that this account lacks admin_storage, so the volume list
          cannot be trusted for this form.
        </Notice>
      ) : null}
    </>
  );
}
