import { useState } from "react";
import {
  IconAlertTriangle,
  IconDownload,
  IconFileImport,
  IconUpload,
} from "@tabler/icons-react";
import { exportCorrections, importCorrections } from "../../api/endpoints";
import type { CorrectionDocument, CorrectionImportReport } from "../../api/types";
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
  StatusPill,
} from "../../design-system/layout";
import { AsyncBoundary, MutationError } from "../../design-system/AsyncBoundary";
import { Button } from "../../design-system/Button";
import { formatCount, formatDateTime } from "../../shared/format";

const MAX_FILE_BYTES = 5 * 1024 * 1024;

type SectionKey = "aliases" | "decisions" | "fieldLocks" | "assetLocks" | "merges";
const SECTIONS: ReadonlyArray<{ key: SectionKey; label: string }> = [
  { key: "aliases", label: "Aliases" },
  { key: "decisions", label: "Match decisions" },
  { key: "fieldLocks", label: "Field locks" },
  { key: "assetLocks", label: "Asset locks" },
  { key: "merges", label: "Merge records" },
];

function downloadJson(filename: string, value: unknown) {
  const blob = new Blob([`${JSON.stringify(value, null, 2)}\n`], {
    type: "application/json",
  });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = filename;
  anchor.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 0);
}

function countSection(document: CorrectionDocument, key: SectionKey) {
  const value = document[key];
  return Array.isArray(value) ? value.length : 0;
}

export function CorrectionTransferPage() {
  usePageTitle("Correction Import / Export");
  const capabilities = useCapabilities();
  const catalogDenied = capabilities.check("admin_catalog") === "denied";
  const exported = useApiResource(
    (signal) => exportCorrections(signal),
    "corrections-export",
  );
  const [document, setDocument] = useState<CorrectionDocument | null>(null);
  const [fileError, setFileError] = useState<string | null>(null);
  const [report, setReport] = useState<CorrectionImportReport | null>(null);
  const dryRun = useMutation((value: CorrectionDocument) =>
    importCorrections(value, true),
  );
  const { notify } = useToast();

  const onFile = async (file: File | undefined) => {
    setFileError(null);
    setReport(null);
    setDocument(null);
    if (!file) return;
    if (file.size > MAX_FILE_BYTES) {
      setFileError(
        "The file exceeds the 5 MiB client-side bound. No request was made.",
      );
      return;
    }
    if (
      !file.name.toLowerCase().endsWith(".json") &&
      file.type !== "application/json"
    ) {
      setFileError(
        "Select a JSON correction document. This endpoint does not accept arbitrary files.",
      );
      return;
    }
    let parsed: unknown;
    try {
      parsed = JSON.parse(await file.text());
    } catch {
      setFileError("The file is not valid JSON. No request was made.");
      return;
    }
    if (
      typeof parsed !== "object" ||
      parsed === null ||
      !("schemaVersion" in parsed) ||
      typeof (parsed as { schemaVersion?: unknown }).schemaVersion !== "number"
    ) {
      setFileError("The document must be an object with a numeric schemaVersion.");
      return;
    }
    setDocument(parsed as CorrectionDocument);
  };

  return (
    <>
      <PageHeader
        title="Correction Import / Export"
        description="Transfer portable correction records. Export is read-only. Import is dry-run only until the pinned contract publishes explicit preview semantics."
      />
      {catalogDenied ? (
        <Notice tone="warning" title="Correction administration is restricted">
          The server reports that this account lacks{" "}
          <span className="mono">admin_catalog</span>.
        </Notice>
      ) : null}

      <div className="split">
        <div className="stack">
          <Panel
            title="Export current corrections"
            icon={<IconDownload size={17} />}
            actions={
              <Button
                icon={<IconDownload size={15} />}
                disabled={!exported.data}
                onClick={() => {
                  if (!exported.data) return;
                  downloadJson(
                    `melodee-corrections-${exported.data.exportedAtMs}.json`,
                    exported.data,
                  );
                  notify({ tone: "success", title: "Correction export downloaded" });
                }}
              >
                Download JSON
              </Button>
            }
          >
            <AsyncBoundary
              status={exported.status}
              error={exported.error}
              data={exported.data}
              onRetry={exported.reload}
              forbiddenCapability="admin_catalog"
              stale={exported.stale}
              updatedAt={exported.updatedAt}
            >
              {exported.data ? (
                <>
                  <KeyValueList
                    items={[
                      { term: "Schema version", value: exported.data.schemaVersion },
                      {
                        term: "Exported at",
                        value: formatDateTime(exported.data.exportedAtMs),
                      },
                      ...SECTIONS.map((section) => ({
                        term: section.label,
                        value: formatCount(countSection(exported.data!, section.key)),
                      })),
                    ]}
                  />
                  <p className="muted-block" style={{ marginTop: 10 }}>
                    The download is the server-returned correction document. Merge
                    journals are evidence records, not a mechanism for replaying merges.
                  </p>
                </>
              ) : null}
            </AsyncBoundary>
          </Panel>

          <Panel
            title="Import a portable correction document"
            icon={<IconFileImport size={17} />}
          >
            <div className="field">
              <label htmlFor="correction-file">Correction JSON file</label>
              <input
                id="correction-file"
                type="file"
                accept="application/json,.json"
                onChange={(event) => void onFile(event.currentTarget.files?.[0])}
                disabled={Boolean(catalogDenied)}
              />
              <small>
                Client-side bound: 5 MiB. Only JSON correction documents are accepted.
              </small>
            </div>
            {fileError ? (
              <Notice
                tone="danger"
                icon={<IconAlertTriangle size={16} />}
                title="Document rejected"
              >
                {fileError}
              </Notice>
            ) : null}
            {document ? (
              <>
                <div className="dialog-entity">
                  <strong>Document loaded</strong>
                  <span>schemaVersion {document.schemaVersion}</span>
                  <div className="muted-block">
                    {SECTIONS.map(
                      (section) =>
                        `${section.label}: ${countSection(document, section.key)}`,
                    ).join(" · ")}
                  </div>
                </div>
                {dryRun.error ? <MutationError error={dryRun.error} /> : null}
                <div className="button-row" style={{ marginTop: 10 }}>
                  <Button
                    variant="primary"
                    icon={<IconUpload size={15} />}
                    pending={dryRun.pending}
                    disabled={Boolean(catalogDenied)}
                    onClick={async () => {
                      if (!document) return;
                      const value = await dryRun.run(document);
                      if (value) {
                        setReport(value);
                        notify({
                          tone: "success",
                          title: "Dry run complete",
                          message: "No correction records were applied.",
                        });
                      }
                    }}
                  >
                    Validate (dry run)
                  </Button>
                  <Button
                    disabled
                    title="Apply remains disabled until the pinned OpenAPI documents preview/dry-run semantics"
                  >
                    Apply import (disabled)
                  </Button>
                </div>
              </>
            ) : null}
          </Panel>

          {report ? (
            <Panel title="Dry-run result" icon={<IconFileImport size={17} />}>
              <KeyValueList
                items={[
                  {
                    term: "Dry run",
                    value: report.dryRun ? (
                      <StatusPill tone="success" label="No writes" />
                    ) : (
                      <StatusPill tone="danger" label="Reported writes" />
                    ),
                  },
                  ...SECTIONS.map((section) => {
                    const counts = report[section.key];
                    return {
                      term: section.label,
                      value: `${formatCount(counts.created)} create · ${formatCount(counts.skipped)} skip · ${formatCount(counts.conflicts)} conflict`,
                    };
                  }),
                ]}
              />
            </Panel>
          ) : null}
        </div>

        <div className="stack">
          <Panel title="Contract status" icon={<IconAlertTriangle size={17} />}>
            <Notice tone="warning" title="Apply is gated">
              <p>
                <span className="mono">adminImportCorrections</span> publishes a{" "}
                <span className="mono">CorrectionDocument</span> request body but no
                documented dry-run query parameter or preview semantics. The committed
                server implementation accepts <span className="mono">?dryRun=true</span>
                ; the UI uses that implementation evidence only for a validation dry
                run.
              </p>
              <p>
                Applying records remains disabled until the contract publishes explicit
                preview semantics. This state is recorded in{" "}
                <span className="mono">
                  design/evidence/implementation/contract-gaps.md
                </span>
                .
              </p>
            </Notice>
            <p className="muted-block">
              No fake dry run is performed in the browser. The dry-run counts above come
              from the API response.
            </p>
          </Panel>
          <Panel title="Portable corrections">
            <p className="muted-block">
              Aliases, scoped match decisions, field locks, asset locks and merge
              evidence are portable. Ingestion and merge replay are not. A correction
              import does not re-read source media and does not create duplicate Track
              identities.
            </p>
          </Panel>
        </div>
      </div>
    </>
  );
}
