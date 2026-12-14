import {
  IconAlertTriangle,
  IconCircleX,
  IconHelpCircle,
  IconRefresh,
  IconShieldCheck,
} from "@tabler/icons-react";
import { getAdminDoctor } from "../../api/endpoints";
import type { DoctorReport } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import { PageHeader, Panel, Notice, StatusPill } from "../../design-system/layout";
import { MetricGrid } from "../../design-system/MetricGrid";
import { DataTable, type Column } from "../../design-system/DataTable";
import { AsyncBoundary, EmptyState } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";
import { formatCount, humanizeToken } from "../../shared/format";

type DoctorCheck = DoctorReport["checks"][number];

const COLUMNS: ReadonlyArray<Column<DoctorCheck>> = [
  {
    key: "check",
    header: "Check",
    render: (check) => (
      <span className="id-cell">
        <span className="row-strong">{check.title}</span>
        <span className="row-sub mono">{check.key}</span>
      </span>
    ),
  },
  {
    key: "status",
    header: "Status",
    render: (check) => (
      <StatusPill
        tone={
          check.status === "ok"
            ? "success"
            : check.status === "warn"
              ? "warning"
              : check.status === "fail"
                ? "danger"
                : "neutral"
        }
        label={humanizeToken(check.status)}
      />
    ),
  },
  { key: "summary", header: "Result", render: (check) => check.summary },
  {
    key: "detail",
    header: "Detail",
    render: (check) => check.detail ?? "—",
  },
  {
    key: "remediation",
    header: "Remediation",
    render: (check) => check.remediation ?? "—",
  },
  {
    key: "latency",
    header: "Latency",
    numeric: true,
    render: (check) =>
      check.latencyMs === undefined || check.latencyMs === null
        ? "—"
        : `${formatCount(check.latencyMs)} ms`,
  },
];

export function DoctorPage() {
  usePageTitle("System Doctor");
  const doctor = useApiResource((signal) => getAdminDoctor(signal), "admin-doctor");
  const data = doctor.data;
  const checks = data?.checks ?? [];
  const failures = checks.filter((check) => check.status === "fail").length;
  const warnings = checks.filter((check) => check.status === "warn").length;
  const notConfigured = checks.filter(
    (check) => check.status === "not_configured",
  ).length;

  return (
    <>
      <PageHeader
        title="System Doctor"
        description="Bounded checks of the database, schema, clock, storage volumes, jobs, SMTP connectivity, providers, compatibility clients and configuration. Every result names an actionable remediation."
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={doctor.reload}
              pending={doctor.refreshing}
            >
              Run checks
            </Button>
            <LinkButton to="/system/configuration">Configuration</LinkButton>
          </>
        }
      />
      <AsyncBoundary
        status={doctor.status}
        error={doctor.error}
        data={data}
        onRetry={doctor.reload}
        loadingLabel="Running system checks"
        forbiddenCapability="admin_jobs"
        stale={doctor.stale}
        updatedAt={doctor.updatedAt}
      >
        {data ? (
          <div className="stack">
            {data.overall !== "ok" ? (
              <Notice
                tone={data.overall === "failed" ? "danger" : "warning"}
                title={
                  data.overall === "failed"
                    ? "The system has a blocking problem"
                    : "The system is degraded"
                }
              >
                {failures > 0 ? `${formatCount(failures)} check(s) failed. ` : ""}
                {warnings > 0 ? `${formatCount(warnings)} warning(s). ` : ""}
                {notConfigured > 0
                  ? `${formatCount(notConfigured)} optional feature(s) are not configured.`
                  : ""}
              </Notice>
            ) : (
              <Notice tone="success" title="All doctor checks passed">
                The configured database, schema, clock, storage, jobs, mail, providers
                and compatibility state reached their expected status.
              </Notice>
            )}
            <MetricGrid
              metrics={[
                {
                  label: "Overall",
                  value: humanizeToken(data.overall),
                  note: "Aggregate of the checks below",
                  icon: <IconShieldCheck size={18} />,
                  tone:
                    data.overall === "ok"
                      ? "success"
                      : data.overall === "failed"
                        ? "danger"
                        : "warning",
                },
                {
                  label: "Failed",
                  value: formatCount(failures),
                  note: "Blocking problems",
                  icon: <IconCircleX size={18} />,
                  tone: failures > 0 ? "danger" : "success",
                },
                {
                  label: "Warnings",
                  value: formatCount(warnings),
                  note: "Needs operator attention",
                  icon: <IconAlertTriangle size={18} />,
                  tone: warnings > 0 ? "warning" : "success",
                },
                {
                  label: "Not configured",
                  value: formatCount(notConfigured),
                  note: "Optional features",
                  icon: <IconHelpCircle size={18} />,
                  tone: "neutral",
                },
              ]}
            />
            <Panel title="Checks" icon={<IconShieldCheck size={17} />} flush>
              {checks.length === 0 ? (
                <EmptyState title="No checks were returned">
                  The doctor response contained no checks; retry the request.
                </EmptyState>
              ) : (
                <DataTable
                  rows={checks}
                  columns={COLUMNS}
                  rowKey={(check) => check.key}
                  caption="System doctor checks"
                  minWidth={1080}
                  rowLabel={(check) => check.title}
                />
              )}
            </Panel>
            <Panel title="What Doctor does not do">
              <p className="muted-block">
                Doctor is read-only. It never changes configuration, restarts a service,
                retries a failed job or deletes storage. Warnings and errors about a
                configured capability appear here; operational actions remain on the
                page that owns them.
              </p>
            </Panel>
          </div>
        ) : null}
      </AsyncBoundary>
    </>
  );
}
