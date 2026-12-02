import { useState } from "react";
import { IconDownload, IconFileText, IconUpload } from "@tabler/icons-react";
import { reconcileLegacy } from "../../api/endpoints";
import type { ReconcileReport } from "../../api/types";
import { useMutation } from "../../shared/useMutation";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import { downloadJson } from "../../shared/download";
import { PageHeader, Panel, Notice, StatusPill } from "../../design-system/layout";
import { MutationError, EmptyState } from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button, LinkButton } from "../../design-system/Button";
import { JsonPreview } from "../../design-system/Disclosure";

const EXAMPLE = `{
  "schemaVersion": 1,
  "tracks": []
}`;

type Outcome = ReconcileReport["outcomes"][number];

const COLUMNS: ReadonlyArray<Column<Outcome>> = [
  {
    key: "legacy",
    header: "Legacy id",
    render: (row) => <span className="mono row-strong">{row.legacyId}</span>,
  },
  { key: "title", header: "Title", render: (row) => row.title },
  {
    key: "status",
    header: "Outcome",
    render: (row) => (
      <StatusPill
        tone={
          row.status === "matched"
            ? "success"
            : row.status === "ambiguous"
              ? "warning"
              : "danger"
        }
        label={row.status}
      />
    ),
  },
  {
    key: "candidates",
    header: "Candidates",
    numeric: true,
    render: (row) => row.candidates.length,
  },
];

export function LegacyReconcilePage() {
  usePageTitle("Legacy Reconciliation");
  const capabilities = useCapabilities();
  const catalogDenied = capabilities.check("admin_catalog") === "denied";
  const [text, setText] = useState(EXAMPLE);
  const [parseError, setParseError] = useState<string | null>(null);
  const [report, setReport] = useState<ReconcileReport | null>(null);
  const mutation = useMutation((document: Record<string, unknown>) =>
    reconcileLegacy(document),
  );
  const { notify } = useToast();

  return (
    <>
      <PageHeader
        title="Legacy Reconciliation"
        description="Inspect matched, ambiguous and unmatched legacy references. The server report is read-only and this page never implies migration writes."
        actions={<LinkButton to="/system/legacy">Back to Legacy preview</LinkButton>}
      />
      <Notice tone="info" title="Report-only boundary">
        No write operation is performed. Downloads serialize the returned report in the
        browser; no invented export endpoint is used.
      </Notice>
      {catalogDenied ? (
        <Notice tone="warning" title="Legacy reconciliation is restricted">
          The server reports that this account lacks admin_catalog.
        </Notice>
      ) : null}
      <div className="split">
        <div className="stack">
          <Panel title="Legacy export" icon={<IconUpload size={17} />}>
            <div className="field">
              <label htmlFor="legacy-reconcile-document">Legacy export JSON</label>
              <textarea
                id="legacy-reconcile-document"
                value={text}
                onChange={(event) => setText(event.target.value)}
                spellCheck={false}
                style={{ minHeight: 220, fontFamily: "var(--font-mono)", fontSize: 12 }}
                disabled={catalogDenied}
              />
              <small>
                Synthetic example only. Maximum client-side document size 1 MB.
              </small>
            </div>
            {parseError ? (
              <Notice tone="danger" title="Document rejected">
                {parseError}
              </Notice>
            ) : null}
            {mutation.error ? <MutationError error={mutation.error} /> : null}
            <div className="button-row">
              <Button
                variant="primary"
                pending={mutation.pending}
                disabled={catalogDenied}
                onClick={async () => {
                  if (text.length > 1_000_000) {
                    setParseError("The pasted document exceeds the 1 MB client bound.");
                    return;
                  }
                  let parsed: unknown;
                  try {
                    parsed = JSON.parse(text);
                  } catch {
                    setParseError(
                      "The document is not valid JSON. No request was made.",
                    );
                    return;
                  }
                  if (
                    typeof parsed !== "object" ||
                    parsed === null ||
                    Array.isArray(parsed) ||
                    typeof (parsed as { schemaVersion?: unknown }).schemaVersion !==
                      "number"
                  ) {
                    setParseError(
                      "The legacy export must be an object with a numeric schemaVersion.",
                    );
                    return;
                  }
                  setParseError(null);
                  const result = await mutation.run(parsed as Record<string, unknown>);
                  if (result) {
                    setReport(result);
                    notify({
                      tone: "success",
                      title: "Reconciliation report generated",
                      message: `${result.rows} row(s); writes: ${String(result.writes)}`,
                    });
                  }
                }}
              >
                Reconcile export
              </Button>
              {report ? (
                <Button
                  icon={<IconDownload size={15} />}
                  onClick={() => {
                    downloadJson("melodee-legacy-reconcile.json", report);
                    notify({
                      tone: "success",
                      title: "Reconciliation report downloaded",
                    });
                  }}
                >
                  Download report
                </Button>
              ) : null}
            </div>
          </Panel>

          {report ? (
            <>
              <Panel title="Summary" icon={<IconFileText size={17} />}>
                <div className="kv">
                  <dt>Rows</dt>
                  <dd>{report.rows}</dd>
                  <dt>Matched</dt>
                  <dd>{report.matched}</dd>
                  <dt>Ambiguous</dt>
                  <dd>{report.ambiguous}</dd>
                  <dt>Unmatched</dt>
                  <dd>{report.unmatched}</dd>
                  <dt>Writes</dt>
                  <dd>
                    {report.writes ? (
                      <StatusPill tone="danger" label="Reported writes" />
                    ) : (
                      <StatusPill tone="success" label="No writes" />
                    )}
                  </dd>
                </div>
              </Panel>
              <Panel title="Outcomes" icon={<IconFileText size={17} />} flush>
                <DataTable
                  rows={report.outcomes}
                  columns={COLUMNS}
                  rowKey={(row) => row.legacyId}
                  caption="Legacy reconciliation outcomes"
                  minWidth={680}
                  empty={<EmptyState title="No outcomes" />}
                />
              </Panel>
              <Panel title="Candidate evidence">
                <JsonPreview
                  value={report.outcomes}
                  title="Reconciliation outcomes (bounded)"
                  maxChars={24_000}
                />
                <p className="muted-block">
                  Candidates are reported per row. An ambiguous result is not resolved
                  automatically and does not create a merge.
                </p>
              </Panel>
            </>
          ) : null}
        </div>
        <div className="stack">
          <Panel title="Why no writes">
            <p className="muted-block">
              Legacy reconciliation is evidence for an operator. The pinned contract
              does not authorize a migration commit here, and merge journals are not
              replayed from a legacy export.
            </p>
          </Panel>
          <Panel title="Download">
            <p className="muted-block">
              The download is the exact returned report serialized by the browser. No
              server export operation is inferred.
            </p>
          </Panel>
        </div>
      </div>
    </>
  );
}
