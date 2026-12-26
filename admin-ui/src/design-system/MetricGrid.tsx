import type { CSSProperties, ReactNode } from "react";
import { Link } from "react-router";

export type Metric = {
  label: string;
  value: ReactNode;
  note?: ReactNode;
  tone?: "neutral" | "success" | "warning" | "danger" | "info";
  icon?: ReactNode;
  to?: string;
  unknown?: boolean;
};

export function MetricCard({ metric }: { metric: Metric }) {
  const body = (
    <div className="kpi">
      {metric.icon ? (
        <div
          className={`kpi-icon ${metric.tone && metric.tone !== "neutral" ? metric.tone : ""}`}
          aria-hidden="true"
        >
          {metric.icon}
        </div>
      ) : null}
      <div>
        <div className="kpi-label">{metric.label}</div>
        <div className={`kpi-value${metric.unknown ? " unknown" : ""}`}>
          {metric.value}
        </div>
        <div className="note">{metric.note}</div>
      </div>
    </div>
  );
  return metric.to ? (
    <Link className="kpi-link" to={metric.to}>
      {body}
    </Link>
  ) : (
    body
  );
}

export function MetricGrid({ metrics }: { metrics: readonly Metric[] }) {
  const count = Math.max(1, Math.min(6, metrics.length));
  return (
    <div className="kpis" style={{ "--kpi-count": count } as CSSProperties}>
      {metrics.map((metric) => (
        <MetricCard key={metric.label} metric={metric} />
      ))}
    </div>
  );
}
