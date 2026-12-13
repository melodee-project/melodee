import { IconDownload, IconRefresh } from "@tabler/icons-react";
import { fetchReportCsv, type ReportRange } from "../../api/endpoints";
import { useMutation } from "../../shared/useMutation";
import { downloadCsv, downloadJson } from "../../shared/download";
import { Button } from "../../design-system/Button";
import { KeyValueList, Panel, StatusPill } from "../../design-system/layout";
import { MutationError } from "../../design-system/AsyncBoundary";
import { formatDateTime, humanizeToken, parseTimestamp } from "../../shared/format";
import { useToast } from "../../design-system/Toast";

export type ReportKind =
  | "catalog"
  | "completeness"
  | "releases/missing-artwork"
  | "artists/missing-artwork"
  | "storage"
  | "providers"
  | "jobs"
  | "quality"
  | "ingestion";

export function ReportExportButtons({
  kind,
  range,
  json,
  disabled,
}: {
  kind: ReportKind;
  range?: ReportRange;
  json: unknown;
  disabled?: boolean;
}) {
  const { notify } = useToast();
  const csv = useMutation(() => fetchReportCsv(kind, range ?? {}));
  return (
    <div className="button-row">
      <Button
        icon={<IconDownload size={15} />}
        disabled={disabled}
        onClick={() => {
          downloadJson(`melodee-${kind}-report.json`, json);
          notify({ tone: "success", title: "JSON report downloaded" });
        }}
      >
        JSON
      </Button>
      <Button
        icon={<IconDownload size={15} />}
        pending={csv.pending}
        disabled={disabled}
        onClick={async () => {
          const result = await csv.run();
          if (result !== null) {
            downloadCsv(`melodee-${kind}-report.csv`, result);
            notify({ tone: "success", title: "CSV report downloaded" });
          }
        }}
      >
        CSV
      </Button>
      {csv.error ? <MutationError error={csv.error} /> : null}
    </div>
  );
}

export function ReportMeta({
  coverage,
  generatedAt,
  dictionaryVersion,
  extra,
}: {
  coverage?: string;
  generatedAt?: string | null;
  dictionaryVersion?: number;
  extra?: Array<{ term: string; value: React.ReactNode }>;
}) {
  return (
    <KeyValueList
      items={[
        ...(coverage
          ? [
              {
                term: "Coverage",
                value: (
                  <StatusPill
                    tone={coverage === "complete" ? "success" : "warning"}
                    label={humanizeToken(coverage)}
                  />
                ),
              },
            ]
          : []),
        ...(generatedAt !== undefined
          ? [
              {
                term: "Generated",
                value: generatedAt
                  ? formatDateTime(parseTimestamp(generatedAt))
                  : "Not returned",
              },
            ]
          : []),
        ...(dictionaryVersion !== undefined
          ? [{ term: "Dictionary version", value: dictionaryVersion }]
          : []),
        ...(extra ?? []),
      ]}
    />
  );
}

export function CountMapTable({
  title,
  values,
  caption,
  unit = "count",
}: {
  title: string;
  values: Record<string, number>;
  caption: string;
  unit?: string;
}) {
  const entries = Object.entries(values).sort(([a], [b]) => a.localeCompare(b));
  return (
    <div>
      <div className="section-title">{title}</div>
      {entries.length === 0 ? (
        <p className="muted-block">No values were returned.</p>
      ) : (
        <div className="table-scroll">
          <table>
            <caption>{caption}</caption>
            <thead>
              <tr>
                <th scope="col">Category</th>
                <th scope="col" className="numeric">
                  {unit}
                </th>
              </tr>
            </thead>
            <tbody>
              {entries.map(([key, value]) => (
                <tr key={key}>
                  <th scope="row">{humanizeToken(key)}</th>
                  <td className="numeric">{value.toLocaleString()}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}

export function ReportRefresh({
  onRefresh,
  pending,
}: {
  onRefresh: () => void;
  pending?: boolean;
}) {
  return (
    <Button icon={<IconRefresh size={15} />} onClick={onRefresh} pending={pending}>
      Refresh
    </Button>
  );
}

export function ReportPanel({
  title,
  children,
  actions,
}: {
  title: string;
  children: React.ReactNode;
  actions?: React.ReactNode;
}) {
  return (
    <Panel title={title} actions={actions}>
      {children}
    </Panel>
  );
}
