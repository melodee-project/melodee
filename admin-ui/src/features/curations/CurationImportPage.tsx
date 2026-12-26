import { useState, type FormEvent } from "react";
import { Link } from "react-router";
import { Checkbox, FileInput, Select, Textarea, TextInput } from "@mantine/core";
import {
  IconArrowLeft,
  IconCheck,
  IconFileImport,
  IconRefresh,
  IconUpload,
} from "@tabler/icons-react";
import {
  applyAdminCurationImport,
  cancelAdminCurationImport,
  createAdminCurationImport,
  getAdminCurationImport,
} from "../../api/endpoints";
import type {
  CurationImportCreate,
  CurationImportRow,
  CurationMetadata,
} from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { usePageTitle } from "../../shared/usePageTitle";
import { PageHeader, Panel, StatusPill } from "../../design-system/layout";
import { AsyncBoundary, MutationError } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";
import { DataTable, type Column } from "../../design-system/DataTable";

const KINDS = [
  { value: "url", label: "Public URL" },
  { value: "paste", label: "Paste text" },
  { value: "csv", label: "CSV file" },
  { value: "tsv", label: "TSV file" },
  { value: "json", label: "Portable JSON" },
  { value: "markdown", label: "Markdown file" },
  { value: "html", label: "Static HTML file" },
  { value: "xlsx", label: "XLSX workbook" },
];

const ORDERINGS = [
  { value: "ranked", label: "Ranked" },
  { value: "chronological", label: "Chronological" },
  { value: "alphabetical", label: "Alphabetical" },
  { value: "unranked", label: "Unranked" },
  { value: "custom", label: "Custom" },
];

const CLASSIFICATIONS = [
  { value: "editorial", label: "Editorial" },
  { value: "award", label: "Award" },
  { value: "community", label: "Community" },
  { value: "aggregate", label: "Aggregate" },
  { value: "commercial", label: "Commercial" },
  { value: "personal", label: "Personal" },
];

function slug(value: string): string {
  return (
    value
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "")
      .slice(0, 80) || "curation"
  );
}

function arrayBufferToBase64(buffer: ArrayBuffer): string {
  const bytes = new Uint8Array(buffer);
  let binary = "";
  for (let index = 0; index < bytes.length; index += 1) {
    binary += String.fromCharCode(bytes[index] ?? 0);
  }
  return btoa(binary);
}

async function filePayload(
  file: File,
  kind: string,
): Promise<{ text?: string; fileBase64?: string }> {
  if (kind === "xlsx") {
    return { fileBase64: arrayBufferToBase64(await file.arrayBuffer()) };
  }
  return { text: await file.text() };
}

export function CurationImportPage() {
  usePageTitle("Curations · Import");
  const [kind, setKind] = useState("url");
  const [url, setUrl] = useState("");
  const [text, setText] = useState("");
  const [file, setFile] = useState<File | null>(null);
  const [title, setTitle] = useState("");
  const [sourceKey, setSourceKey] = useState("local");
  const [sourceName, setSourceName] = useState("Local import");
  const [curationKey, setCurationKey] = useState("");
  const [editionKey, setEditionKey] = useState("initial");
  const [ordering, setOrdering] = useState("ranked");
  const [classification, setClassification] = useState("editorial");
  const [scoring, setScoring] = useState(true);
  const [importId, setImportId] = useState("");
  const [curationId, setCurationId] = useState("");
  const [localError, setLocalError] = useState<string | null>(null);

  const create = useMutation(createAdminCurationImport);
  const apply = useMutation(applyAdminCurationImport);
  const cancel = useMutation(cancelAdminCurationImport);
  const preview = useApiResource(
    (signal) => getAdminCurationImport(importId, signal),
    `curation-import:${importId}`,
    { enabled: Boolean(importId) },
  );

  const submit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    setLocalError(null);
    setCurationId("");
    if (kind === "url" && !url.trim()) {
      setLocalError("Enter a public document URL.");
      return;
    }
    if (kind === "paste" && !text.trim()) {
      setLocalError("Paste the source list before continuing.");
      return;
    }
    if (!["url", "paste"].includes(kind) && !file) {
      setLocalError("Choose the source file before continuing.");
      return;
    }
    let payload: { text?: string; fileBase64?: string } = {};
    let fileName: string | undefined;
    if (file) {
      fileName = file.name;
      try {
        payload = await filePayload(file, kind);
      } catch {
        setLocalError("The selected file could not be read in the browser.");
        return;
      }
    }
    const cleanTitle =
      title.trim() || file?.name.replace(/\.[^.]+$/, "") || "Imported Curation";
    const metadata: CurationMetadata = {
      sourceKey: sourceKey.trim() || "local",
      sourceName: sourceName.trim() || "Local import",
      curationKey: curationKey.trim() || slug(cleanTitle),
      editionKey: editionKey.trim() || "initial",
      title: cleanTitle,
      classification,
      ordering,
      scoringSuggested: scoring,
      tags: [],
      exclusions: [],
    };
    const body: CurationImportCreate = {
      inputKind: kind as CurationImportCreate["inputKind"],
      metadata,
      fileName,
      text: kind === "paste" ? text : payload.text,
      url: kind === "url" ? url.trim() : undefined,
      fileBase64: payload.fileBase64,
    };
    const created = await create.run(body);
    if (created) {
      setImportId(created.id);
      preview.reload();
    }
  };

  if (importId) {
    const detail = preview.data;
    const rows = detail?.rows ?? [];
    const hasDiagnostics = (detail?.diagnostics.length ?? 0) > 0;
    const publishBlocked =
      !detail ||
      detail.status === "failed" ||
      detail.status === "cancelled" ||
      detail.status === "published" ||
      rows.length === 0 ||
      hasDiagnostics;
    const columns: ReadonlyArray<Column<CurationImportRow>> = [
      { key: "line", header: "Line", render: (row) => row.lineNumber },
      {
        key: "rank",
        header: "Rank / tier",
        render: (row) => row.sourceRank ?? row.rawRankLabel ?? row.tier ?? "—",
      },
      {
        key: "release",
        header: "Release",
        render: (row) => (
          <div>
            <strong>{row.printedRelease}</strong>
            <div className="muted-block">{row.printedArtist}</div>
            {row.diagnostic ? (
              <div className="curation-diagnostic">{row.diagnostic}</div>
            ) : null}
          </div>
        ),
      },
      {
        key: "year",
        header: "Year",
        render: (row) => row.printedYear ?? "—",
      },
      {
        key: "included",
        header: "Included",
        render: (row) =>
          row.included ? (
            <StatusPill tone="success" label="Yes" />
          ) : (
            <StatusPill tone="danger" label="No" />
          ),
      },
    ];
    return (
      <>
        <PageHeader
          eyebrow="Library · Curations"
          title="Review import"
          description="The draft is not published until you apply this exact revision. Diagnostics and unmatched entries remain visible."
          actions={
            <>
              <LinkButton to="/library/curations" icon={<IconArrowLeft size={15} />}>
                Curations
              </LinkButton>
              <Button
                variant="secondary"
                onClick={() => {
                  setImportId("");
                  setCurationId("");
                }}
              >
                Edit input
              </Button>
              <Button
                variant={detail?.status === "failed" ? "secondary" : "primary"}
                icon={<IconCheck size={15} />}
                pending={apply.pending}
                disabled={publishBlocked}
                onClick={() => {
                  if (!detail) return;
                  void (async () => {
                    const result = await apply.run(importId, {
                      expectedRevision: detail.revision,
                    });
                    if (result) {
                      const next = (result as { curationId?: string }).curationId;
                      if (next) setCurationId(next);
                      preview.reload();
                    }
                  })();
                }}
              >
                Publish revision
              </Button>
            </>
          }
        />
        <Panel
          title="Staged draft"
          actions={
            <Button
              compact
              icon={<IconRefresh size={14} />}
              onClick={() => preview.reload()}
              pending={preview.refreshing}
            >
              Refresh
            </Button>
          }
        >
          <div className="curation-import-summary">
            <div>
              <span className="muted-block">Title</span>
              <strong>{detail?.metadata.title ?? "—"}</strong>
            </div>
            <div>
              <span className="muted-block">Status</span>
              <StatusPill
                tone={
                  detail?.status === "staged"
                    ? "warning"
                    : detail?.status === "failed"
                      ? "danger"
                      : "success"
                }
                label={detail?.status ?? "loading"}
              />
            </div>
            <div>
              <span className="muted-block">Revision</span>
              <strong>{detail?.revision ?? "—"}</strong>
            </div>
            <div>
              <span className="muted-block">Rows</span>
              <strong>{rows.length}</strong>
            </div>
            <div>
              <span className="muted-block">Diagnostics</span>
              <strong>{detail?.diagnostics.length ?? 0}</strong>
            </div>
          </div>
          {hasDiagnostics ? (
            <div className="curation-diagnostics-block">
              <p role="status" className="muted-block">
                Resolve the diagnostics below in the source input before publishing this
                draft.
              </p>
              <ul className="curation-diagnostics">
                {detail?.diagnostics.map((diagnostic, index) => (
                  <li key={`${diagnostic.code}-${index}`}>
                    <span className="mono-value">{diagnostic.code}</span>{" "}
                    {diagnostic.message}
                    {diagnostic.line ? ` (line ${diagnostic.line})` : ""}
                  </li>
                ))}
              </ul>
            </div>
          ) : null}
          <MutationError error={create.error} title="Import not created" />
          <MutationError error={apply.error} title="Import not published" />
          {curationId ? (
            <p>
              Published.{" "}
              <Link to={`/library/curations/${curationId}`}>Open the Curation</Link>.
            </p>
          ) : null}
          <AsyncBoundary
            status={preview.status}
            error={preview.error}
            data={detail}
            onRetry={preview.reload}
            forbiddenCapability="admin_catalog"
            loadingLabel="Loading the staged import"
          >
            <DataTable
              rows={rows}
              columns={columns}
              rowKey={(row) => `${row.lineNumber}-${row.printedRelease}`}
              caption="Staged Curation rows"
              rowLabel={(row) => `${row.printedArtist} — ${row.printedRelease}`}
              empty="The import contains no candidate rows."
            />
          </AsyncBoundary>
          {detail && detail.status !== "published" ? (
            <div className="dialog-actions">
              <Button
                variant="danger"
                pending={cancel.pending}
                onClick={() => {
                  void (async () => {
                    await cancel.run(importId);
                    preview.reload();
                  })();
                }}
              >
                Cancel import
              </Button>
            </div>
          ) : null}
        </Panel>
      </>
    );
  }

  return (
    <>
      <PageHeader
        eyebrow="Library · Curations"
        title="Import a Curation"
        description="Create a reviewed draft from a public page, pasted text or a bounded file. Imported claims remain evidence until the edition is published."
        actions={
          <LinkButton to="/library/curations" icon={<IconArrowLeft size={15} />}>
            Curations
          </LinkButton>
        }
      />
      <Panel title="Source" icon={<IconFileImport size={16} />}>
        <form className="curation-import-form" onSubmit={(event) => void submit(event)}>
          <Select
            label="Input"
            value={kind}
            data={KINDS}
            onChange={(value) => setKind(value ?? "url")}
            allowDeselect={false}
          />
          {kind === "url" ? (
            <TextInput
              label="Public URL"
              value={url}
              onChange={(event) => setUrl(event.currentTarget.value)}
              placeholder="https://example.org/ranked-list"
              required
            />
          ) : null}
          {kind === "paste" ? (
            <Textarea
              label="Pasted list"
              value={text}
              onChange={(event) => setText(event.currentTarget.value)}
              autosize
              minRows={6}
              placeholder="Rank | Artist | Release | Year"
              required
            />
          ) : null}
          {!["url", "paste"].includes(kind) ? (
            <FileInput
              label="Source file"
              value={file}
              onChange={setFile}
              accept={
                kind === "xlsx"
                  ? ".xlsx"
                  : kind === "csv"
                    ? ".csv"
                    : kind === "tsv"
                      ? ".tsv"
                      : kind === "json"
                        ? ".json"
                        : kind === "markdown"
                          ? ".md,.markdown"
                          : ".html,.htm"
              }
              required
            />
          ) : null}
          <div className="curation-import-metadata">
            <TextInput
              label="Title"
              value={title}
              onChange={(event) => setTitle(event.currentTarget.value)}
              placeholder="Best of the decade"
              maxLength={500}
            />
            <TextInput
              label="Source key"
              value={sourceKey}
              onChange={(event) => setSourceKey(event.currentTarget.value)}
              placeholder="local"
            />
            <TextInput
              label="Source name"
              value={sourceName}
              onChange={(event) => setSourceName(event.currentTarget.value)}
              placeholder="Local import"
            />
            <TextInput
              label="Curation key"
              value={curationKey}
              onChange={(event) => setCurationKey(event.currentTarget.value)}
              placeholder="best-of-the-decade"
            />
            <TextInput
              label="Edition key"
              value={editionKey}
              onChange={(event) => setEditionKey(event.currentTarget.value)}
              placeholder="initial"
            />
            <Select
              label="Ordering"
              value={ordering}
              data={ORDERINGS}
              onChange={(value) => setOrdering(value ?? "ranked")}
            />
            <Select
              label="Classification"
              value={classification}
              data={CLASSIFICATIONS}
              onChange={(value) => setClassification(value ?? "editorial")}
            />
            <Checkbox
              label="Suggest scoring"
              checked={scoring}
              onChange={(event) => setScoring(event.currentTarget.checked)}
            />
          </div>
          {localError ? (
            <p role="alert" className="error-text">
              {localError}
            </p>
          ) : null}
          <MutationError error={create.error} title="Import not created" />
          <div className="dialog-actions">
            <Button
              type="submit"
              variant="primary"
              icon={<IconUpload size={15} />}
              pending={create.pending}
            >
              Create draft
            </Button>
          </div>
        </form>
      </Panel>
    </>
  );
}
