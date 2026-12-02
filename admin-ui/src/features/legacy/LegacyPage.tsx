import { useState } from "react";
import { IconAlertTriangle, IconFileText, IconUpload } from "@tabler/icons-react";
import { getLegacyTrackFields, previewLegacy } from "../../api/endpoints";
import type { LegacyInventory, LegacyPreview } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import { PageHeader, Panel, Notice, StatusPill } from "../../design-system/layout";
import {
  AsyncBoundary,
  ForbiddenState,
  MutationError,
  EmptyState,
} from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button, LinkButton } from "../../design-system/Button";

const EXAMPLE = `{
  "schemaVersion": 1,
  "tracks": []
}`;

type LegacyField = LegacyInventory["fields"][number];

const FIELD_COLUMNS: ReadonlyArray<Column<LegacyField>> = [
  {
    key: "legacy",
    header: "Legacy field",
    render: (field) => <span className="mono row-strong">{field.legacy}</span>,
  },
  {
    key: "ownership",
    header: "Native ownership",
    render: (field) => field.nativeOwnership,
  },
  { key: "disposition", header: "Disposition", render: (field) => field.disposition },
  { key: "note", header: "Note", render: (field) => field.note },
];

function parseDocument(text: string): {
  document: Record<string, unknown> | null;
  error: string | null;
} {
  if (text.length > 1_000_000)
    return {
      document: null,
      error: "The pasted document exceeds the 1 MB client bound.",
    };
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    return {
      document: null,
      error: "The document is not valid JSON. No request was made.",
    };
  }
  if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
    return { document: null, error: "The legacy export must be a JSON object." };
  }
  if (typeof (parsed as { schemaVersion?: unknown }).schemaVersion !== "number") {
    return {
      document: null,
      error: "The legacy export requires a numeric schemaVersion.",
    };
  }
  return { document: parsed as Record<string, unknown>, error: null };
}

export function LegacyPage() {
  usePageTitle("Legacy Migration Preview");
  const capabilities = useCapabilities();
  const catalogDenied = capabilities.check("admin_catalog") === "denied";
  const inventory = useApiResource(
    (signal) => getLegacyTrackFields(signal),
    "legacy-fields",
  );
  const [text, setText] = useState(EXAMPLE);
  const [parseError, setParseError] = useState<string | null>(null);
  const preview = useMutation((document: Record<string, unknown>) =>
    previewLegacy(document),
  );
  const { notify } = useToast();

  return (
    <>
      <PageHeader
        title="Legacy Migration Preview"
        description="Inspect legacy Track fields and reconcile exported data without writes. This is a preview and reconciliation report, not a migration commit."
        actions={
          <LinkButton to="/system/legacy/reconcile">Open reconciliation</LinkButton>
        }
      />
      <Notice
        tone="info"
        icon={<IconAlertTriangle size={16} />}
        title="Read-only preview"
      >
        <span className="mono">adminLegacyPreview</span> and{" "}
        <span className="mono">adminLegacyReconcile</span> return preview/report
        evidence. The contract does not authorize a migration write; the UI offers no
        commit button and does not imply that data was migrated.
      </Notice>
      {catalogDenied ? (
        <Notice tone="warning" title="Legacy preview is restricted">
          The server reports that this account lacks{" "}
          <span className="mono">admin_catalog</span>.
        </Notice>
      ) : null}
      <div className="split">
        <div className="stack">
          <Panel title="Track field inventory" icon={<IconFileText size={17} />} flush>
            {catalogDenied ? (
              <div className="panel-body">
                <ForbiddenState capability="admin_catalog" retry={inventory.reload} />
              </div>
            ) : (
              <AsyncBoundary
                status={inventory.status}
                error={inventory.error}
                data={inventory.data}
                onRetry={inventory.reload}
                isEmpty={
                  (inventory.data?.fields.length ?? 0) === 0 &&
                  inventory.status === "ready"
                }
                emptyTitle="No legacy field inventory"
                emptyBody="The API returned no legacy field disposition rows."
                forbiddenCapability="admin_catalog"
                stale={inventory.stale}
                updatedAt={inventory.updatedAt}
              >
                <DataTable
                  rows={inventory.data?.fields ?? []}
                  columns={FIELD_COLUMNS}
                  rowKey={(field) => field.legacy}
                  caption="Legacy Track field dispositions"
                  minWidth={720}
                  empty={<EmptyState title="No legacy field inventory" />}
                />
              </AsyncBoundary>
            )}
          </Panel>

          <Panel title="Preview a legacy export" icon={<IconUpload size={17} />}>
            <div className="field">
              <label htmlFor="legacy-document">Legacy export JSON</label>
              <textarea
                id="legacy-document"
                value={text}
                onChange={(event) => setText(event.target.value)}
                spellCheck={false}
                style={{ minHeight: 220, fontFamily: "var(--font-mono)", fontSize: 12 }}
                disabled={catalogDenied}
              />
              <small>
                Synthetic example only. No real media, private paths or account data is
                included. The document is bounded client-side to 1 MB.
              </small>
            </div>
            {parseError ? (
              <Notice tone="danger" title="Document rejected">
                {parseError}
              </Notice>
            ) : null}
            {preview.error ? <MutationError error={preview.error} /> : null}
            <div className="button-row">
              <Button
                variant="primary"
                pending={preview.pending}
                disabled={catalogDenied}
                onClick={async () => {
                  const parsed = parseDocument(text);
                  setParseError(parsed.error);
                  if (!parsed.document) return;
                  const result = await preview.run(parsed.document);
                  if (result) {
                    notify({
                      tone: "success",
                      title: "Preview generated",
                      message: `${result.rows} row(s); writes: ${String(result.writes)}`,
                    });
                  }
                }}
              >
                Preview export
              </Button>
            </div>
          </Panel>

          {preview.result ? <LegacyPreviewView preview={preview.result} /> : null}
        </div>
        <div className="stack">
          <Panel title="Boundary">
            <p className="muted-block">
              Supported legacy fields and dispositions come from the server inventory.
              This page does not invent mappings beyond the returned list.
            </p>
            <p className="muted-block">
              Unknown fields are reported, not silently dropped. Rejected rows keep
              their reasons.
            </p>
          </Panel>
          <Panel title="Reconciliation">
            <p className="muted-block">
              Reconciliation compares accepted rows against canonical identities and
              reports matched, ambiguous and unmatched outcomes without writing.
            </p>
            <LinkButton to="/system/legacy/reconcile">Open reconciliation</LinkButton>
          </Panel>
        </div>
      </div>
    </>
  );
}

function LegacyPreviewView({ preview }: { preview: LegacyPreview }) {
  return (
    <>
      <Panel title="Preview summary" icon={<IconFileText size={17} />}>
        <div className="kv">
          <dt>Rows</dt>
          <dd>{preview.rows}</dd>
          <dt>Accepted</dt>
          <dd>{preview.accepted.length}</dd>
          <dt>Rejected</dt>
          <dd>{preview.rejected.length}</dd>
          <dt>Unknown fields</dt>
          <dd>{preview.hasUnknownFields ? "Present" : "None"}</dd>
          <dt>Writes</dt>
          <dd>
            {preview.writes ? (
              <StatusPill tone="danger" label="Reported writes" />
            ) : (
              <StatusPill tone="success" label="No writes" />
            )}
          </dd>
          <dt>Schema version</dt>
          <dd>{preview.schemaVersion}</dd>
        </div>
      </Panel>
      <Panel title="Accepted rows" flush>
        <div className="table-scroll">
          <table>
            <caption>Accepted legacy rows</caption>
            <thead>
              <tr>
                <th scope="col">Legacy id</th>
                <th scope="col">Title</th>
                <th scope="col">Album</th>
                <th scope="col">File</th>
                <th scope="col">Duration</th>
                <th scope="col">Deferred fields</th>
              </tr>
            </thead>
            <tbody>
              {preview.accepted.map((row) => (
                <tr key={row.legacyId}>
                  <td className="mono">{row.legacyId}</td>
                  <td>{row.title}</td>
                  <td>{row.albumId ?? "—"}</td>
                  <td>{row.fileName ?? "—"}</td>
                  <td className="numeric">
                    {row.durationMs ? `${Math.round(row.durationMs / 1000)} s` : "—"}
                  </td>
                  <td>{row.deferredFields.join(", ") || "None"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </Panel>
      <Panel title="Rejected rows" flush>
        {preview.rejected.length === 0 ? (
          <EmptyState title="No rejected rows" />
        ) : (
          <div className="table-scroll">
            <table>
              <caption>Rejected legacy rows and reasons</caption>
              <thead>
                <tr>
                  <th scope="col">Index</th>
                  <th scope="col">Reasons</th>
                </tr>
              </thead>
              <tbody>
                {preview.rejected.map((row) => (
                  <tr key={row.index}>
                    <td className="numeric">{row.index}</td>
                    <td>{row.reasons.join("; ")}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </Panel>
    </>
  );
}
