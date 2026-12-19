import { useCallback, useEffect, useRef, useState, type DragEvent } from "react";
import { IconFileSearch, IconLock, IconUpload } from "@tabler/icons-react";
import { describeApiError } from "../../api/errors";
import { getSidecarInspectorManifest, inspectSidecar } from "../../api/endpoints";
import type {
  SidecarInspectionReport,
  SidecarInspectionSection,
  SidecarInspectorManifest,
} from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { AsyncBoundary, ForbiddenState } from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button } from "../../design-system/Button";
import {
  KeyValueList,
  Notice,
  PageHeader,
  Panel,
  StatusPill,
} from "../../design-system/layout";
import { formatBytes } from "../../shared/format";

const OUTCOMES: Record<
  SidecarInspectionReport["outcome"],
  { label: string; tone: "success" | "warning" | "danger" | "info" }
> = {
  parsed: { label: "Parsed", tone: "success" },
  parsedWithWarnings: { label: "Parsed with warnings", tone: "warning" },
  unparsed: { label: "Not parsed", tone: "danger" },
};

const DIAGNOSTIC_TONES: Record<string, "info" | "warning" | "danger"> = {
  info: "info",
  warning: "warning",
  error: "danger",
};

type DiagnosticRow = {
  key: string;
  severity: string;
  code: string;
  message: string;
  location: string;
};

const DIAGNOSTIC_COLUMNS: ReadonlyArray<Column<DiagnosticRow>> = [
  {
    key: "severity",
    header: "Severity",
    render: (row) => (
      <StatusPill
        tone={DIAGNOSTIC_TONES[row.severity] ?? "info"}
        label={row.severity}
      />
    ),
  },
  { key: "location", header: "Location", render: (row) => row.location },
  {
    key: "code",
    header: "Code",
    render: (row) => <code>{row.code}</code>,
  },
  { key: "message", header: "Message", render: (row) => row.message },
];

function fileExtension(name: string): string | null {
  const index = name.lastIndexOf(".");
  if (index < 1 || index === name.length - 1) return null;
  return name.slice(index + 1).toLowerCase();
}

function acceptedExtensions(manifest: SidecarInspectorManifest): string[] {
  return manifest.formats.flatMap((format) =>
    format.extensions.map((extension) => extension.toLowerCase()),
  );
}

function diagnosticLocation(
  row: SidecarInspectionReport["diagnostics"]["items"][number],
): string {
  if (row.line !== undefined) return `line ${row.line}`;
  return row.location ?? "—";
}

function sectionContent(section: SidecarInspectionSection) {
  if (section.fields) {
    return (
      <div className="file-inspector-fields">
        <KeyValueList
          items={section.fields.map((item) => ({
            term: item.label,
            value: item.value,
          }))}
        />
      </div>
    );
  }
  if (section.columns && section.rows) {
    const rows = section.rows.map((cells, index) => ({
      key: `${index}-${cells[0] ?? ""}`,
      cells,
    }));
    const columns: ReadonlyArray<Column<{ key: string; cells: string[] }>> =
      section.columns.map((label, index) => ({
        key: `${index}`,
        header: label,
        render: (row) => row.cells[index] ?? "—",
      }));
    const total = section.totalRows ?? rows.length;
    return (
      <>
        <DataTable
          rows={rows}
          columns={columns}
          rowKey={(row) => row.key}
          caption={section.title}
          minWidth={Math.max(420, section.columns.length * 150)}
        />
        {section.truncated ? (
          <p className="file-inspector-truncation" role="status">
            Showing the first {rows.length} of {total} rows.
          </p>
        ) : null}
      </>
    );
  }
  return null;
}

export function FileInspectorPage() {
  usePageTitle("File Inspector");
  const capabilities = useCapabilities();
  const storageDenied = capabilities.check("admin_storage") === "denied";
  const manifest = useApiResource(
    (signal) => getSidecarInspectorManifest(signal),
    "sidecar-inspector-manifest",
    { enabled: !storageDenied },
  );
  const [dragging, setDragging] = useState(false);
  const dragDepth = useRef(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const abortRef = useRef<AbortController | null>(null);
  const requestSequence = useRef(0);
  const mounted = useRef(true);
  const [selected, setSelected] = useState<File | null>(null);
  const [loading, setLoading] = useState(false);
  const [report, setReport] = useState<SidecarInspectionReport | null>(null);
  const [requestError, setRequestError] = useState<unknown>(null);
  const [localError, setLocalError] = useState<string | null>(null);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      abortRef.current?.abort();
    };
  }, []);

  const inspect = useCallback((file: File) => {
    abortRef.current?.abort();
    const controller = new AbortController();
    const sequence = requestSequence.current + 1;
    requestSequence.current = sequence;
    abortRef.current = controller;
    setSelected(file);
    setReport(null);
    setRequestError(null);
    setLocalError(null);
    setLoading(true);
    inspectSidecar(file, controller.signal)
      .then((result) => {
        if (!mounted.current || requestSequence.current !== sequence) return;
        setReport(result);
        setSelected(null);
      })
      .catch((error: unknown) => {
        if (!mounted.current || requestSequence.current !== sequence) return;
        if (error instanceof Error && error.name === "AbortError") return;
        setRequestError(error);
      })
      .finally(() => {
        if (!mounted.current || requestSequence.current !== sequence) return;
        setLoading(false);
        abortRef.current = null;
      });
  }, []);

  const acceptFile = useCallback(
    (file: File) => {
      const current = manifest.data;
      if (!current) {
        setLocalError(
          "The supported sidecar formats could not be loaded. Retry before choosing a file.",
        );
        return;
      }
      const extension = fileExtension(file.name);
      if (!extension || !acceptedExtensions(current).includes(extension)) {
        setLocalError(
          `“${file.name}” is not a supported sidecar. Use ${current.formats
            .flatMap((format) => format.extensions.map((value) => `.${value}`))
            .join(", ")}.`,
        );
        return;
      }
      if (file.size > current.maxBytes) {
        setLocalError(
          `“${file.name}” is ${formatBytes(file.size)}, above the ${formatBytes(current.maxBytes)} sidecar limit.`,
        );
        return;
      }
      inspect(file);
    },
    [inspect, manifest.data],
  );

  const selectFiles = useCallback(
    (files: FileList | File[]) => {
      const list = Array.from(files);
      if (list.length !== 1) {
        setLocalError("Choose or drop one sidecar at a time.");
        return;
      }
      acceptFile(list[0]!);
    },
    [acceptFile],
  );

  const onDragEnter = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault();
    dragDepth.current += 1;
    setDragging(true);
  };
  const onDragOver = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault();
    event.dataTransfer.dropEffect = "copy";
  };
  const onDragLeave = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault();
    dragDepth.current = Math.max(0, dragDepth.current - 1);
    if (dragDepth.current === 0) setDragging(false);
  };
  const onDrop = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault();
    dragDepth.current = 0;
    setDragging(false);
    selectFiles(event.dataTransfer.files);
  };

  const clear = () => {
    abortRef.current?.abort();
    abortRef.current = null;
    requestSequence.current += 1;
    setSelected(null);
    setLoading(false);
    setReport(null);
    setRequestError(null);
    setLocalError(null);
    if (inputRef.current) inputRef.current.value = "";
  };

  const retry = () => {
    if (selected) inspect(selected);
  };

  const reportError = requestError
    ? describeApiError(requestError)
    : localError
      ? { title: "This file cannot be inspected", detail: localError, retryable: false }
      : null;

  return (
    <>
      <PageHeader
        eyebrow="Ingest"
        title="File Inspector"
        description="Drop a sidecar to see how Melodee reads it. The file is sent to the API for this one inspection and is not stored or applied to anything."
        actions={
          report || selected || reportError ? (
            <Button onClick={clear}>Clear inspection</Button>
          ) : null
        }
      />
      {storageDenied ? (
        <ForbiddenState capability="admin_storage" />
      ) : (
        <AsyncBoundary
          status={manifest.status}
          error={manifest.error}
          data={manifest.data}
          onRetry={manifest.reload}
          loadingLabel="Loading supported sidecars"
          forbiddenCapability="admin_storage"
        >
          {manifest.data ? (
            <>
              <Panel
                title="Inspect a sidecar"
                icon={<IconFileSearch size={18} />}
                sub={`One file, up to ${formatBytes(manifest.data.maxBytes)}. CUE, NFO, M3U/M3U8, SFV, LOG, TXT and JSON.`}
              >
                <div
                  role="group"
                  aria-label="Sidecar drop target"
                  className={`file-inspector-drop${dragging ? " dragging" : ""}`}
                  onDragEnter={onDragEnter}
                  onDragOver={onDragOver}
                  onDragLeave={onDragLeave}
                  onDrop={onDrop}
                >
                  <IconUpload size={26} aria-hidden="true" />
                  <div>
                    <strong>Drag and drop a sidecar here</strong>
                    <p>
                      Or choose one file from this computer. Supported formats and the
                      byte limit come from the API.
                    </p>
                  </div>
                  <Button
                    icon={<IconUpload size={15} />}
                    onClick={() => inputRef.current?.click()}
                    pending={loading}
                    disabled={loading}
                  >
                    Choose sidecar
                  </Button>
                  <input
                    ref={inputRef}
                    className="visually-hidden"
                    type="file"
                    tabIndex={-1}
                    aria-label="Choose a sidecar file"
                    accept={manifest.data.formats
                      .flatMap((format) =>
                        format.extensions.map((value) => `.${value}`),
                      )
                      .join(",")}
                    onChange={(event) => {
                      const files = event.currentTarget.files;
                      if (files) selectFiles(files);
                      event.currentTarget.value = "";
                    }}
                  />
                </div>
                <div className="visually-hidden" aria-live="polite">
                  {loading
                    ? `Inspecting ${selected?.name ?? "the sidecar"}.`
                    : report
                      ? `Finished inspecting ${report.file.name}.`
                      : ""}
                </div>
              </Panel>

              {loading ? (
                <Notice tone="info" title="Inspecting the sidecar">
                  The file is being parsed in the API. It is not stored.
                </Notice>
              ) : null}

              {reportError ? (
                <Notice
                  tone="danger"
                  title={reportError.title}
                  actions={
                    requestError && selected && reportError.retryable ? (
                      <Button onClick={retry}>Retry inspection</Button>
                    ) : undefined
                  }
                >
                  {reportError.detail}
                  {requestError && reportError.retryable
                    ? " The API does not retain the file; inspect it again to retry."
                    : ""}
                </Notice>
              ) : null}

              {report ? (
                <div className="file-inspector-report">
                  <Panel
                    title={report.file.name}
                    icon={<IconFileSearch size={18} />}
                    sub={`${report.parser.label}. This report describes this file only; it is not the result of merging it with other evidence.`}
                    actions={
                      <StatusPill
                        tone={OUTCOMES[report.outcome].tone}
                        label={OUTCOMES[report.outcome].label}
                      />
                    }
                  >
                    <KeyValueList
                      items={[
                        {
                          term: "File",
                          value: `${report.file.bytes.toLocaleString()} bytes (${formatBytes(report.file.bytes)})`,
                        },
                        {
                          term: "Encoding",
                          value: report.file.encoding
                            ? `${report.file.encoding}${report.file.encodingInferred ? " (inferred)" : ""}`
                            : "Not decoded",
                        },
                        {
                          term: "Lines",
                          value:
                            report.file.lineCount === undefined ||
                            report.file.lineCount === null
                              ? "Not decoded"
                              : `${report.file.lineCount.toLocaleString()} (${(report.file.nonBlankLineCount ?? 0).toLocaleString()} non-blank)`,
                        },
                        {
                          term: "Longest line",
                          value:
                            report.file.longestLineChars === undefined ||
                            report.file.longestLineChars === null
                              ? "Not decoded"
                              : `${report.file.longestLineChars.toLocaleString()} characters`,
                        },
                        ...report.metrics.map((metric) => ({
                          term: metric.label,
                          value: metric.value,
                        })),
                      ]}
                    />
                  </Panel>

                  {report.sections.map((section) => (
                    <Panel key={section.key} title={section.title}>
                      {sectionContent(section)}
                    </Panel>
                  ))}

                  <Panel
                    title="Diagnostics"
                    sub={`${report.diagnostics.error} errors, ${report.diagnostics.warning} warnings, ${report.diagnostics.info} informational.`}
                  >
                    {report.diagnostics.items.length === 0 ? (
                      <p>No parser diagnostics were reported.</p>
                    ) : (
                      <>
                        <DataTable
                          rows={report.diagnostics.items.map((diagnostic, index) => ({
                            key: `${index}-${diagnostic.code}-${diagnostic.line ?? ""}`,
                            severity: diagnostic.severity,
                            code: diagnostic.code,
                            message: diagnostic.message,
                            location: diagnosticLocation(diagnostic),
                          }))}
                          columns={DIAGNOSTIC_COLUMNS}
                          rowKey={(row) => row.key}
                          caption="Parser diagnostics"
                          minWidth={720}
                        />
                        {report.diagnostics.truncated ? (
                          <p className="file-inspector-truncation" role="status">
                            Showing the first {report.diagnostics.items.length} of{" "}
                            {report.diagnostics.total} diagnostics.
                          </p>
                        ) : null}
                      </>
                    )}
                  </Panel>

                  <Panel title="About this inspection" icon={<IconLock size={18} />}>
                    <ul className="file-inspector-notes">
                      {report.notes.map((note) => (
                        <li key={note}>{note}</li>
                      ))}
                    </ul>
                  </Panel>
                </div>
              ) : null}
            </>
          ) : null}
        </AsyncBoundary>
      )}
    </>
  );
}
