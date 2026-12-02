import type { ReactNode } from "react";
import { Tooltip } from "@mantine/core";

export function PageHeader({
  title,
  description,
  actions,
  eyebrow,
}: {
  title: string;
  description?: ReactNode;
  actions?: ReactNode;
  eyebrow?: string;
}) {
  return (
    <div className="page-head">
      <div className="title-block">
        {eyebrow ? <div className="eyebrow">{eyebrow}</div> : null}
        <h1>{title}</h1>
        {description ? <p>{description}</p> : null}
      </div>
      {actions ? <div className="head-actions">{actions}</div> : null}
    </div>
  );
}

export function Panel({
  title,
  icon,
  actions,
  children,
  flush = false,
  as: As = "section",
  bodyClassName,
  sub,
  id,
  className,
}: {
  title?: ReactNode;
  icon?: ReactNode;
  actions?: ReactNode;
  children: ReactNode;
  flush?: boolean;
  as?: "section" | "div" | "article";
  bodyClassName?: string;
  sub?: ReactNode;
  id?: string;
  className?: string;
}) {
  return (
    <As
      className={`panel${className ? ` ${className}` : ""}`}
      id={id}
      aria-labelledby={id && title ? `${id}-title` : undefined}
    >
      {title ? (
        <div className="panel-head">
          <h2 id={id ? `${id}-title` : undefined}>
            {icon}
            <span>{title}</span>
            {sub ? <span className="head-sub">{sub}</span> : null}
          </h2>
          {actions ? <div className="button-row">{actions}</div> : null}
        </div>
      ) : null}
      <div
        className={`panel-body${flush ? " flush" : ""}${bodyClassName ? ` ${bodyClassName}` : ""}`}
      >
        {children}
      </div>
    </As>
  );
}

export function SectionHeader({
  title,
  hint,
  actions,
}: {
  title: ReactNode;
  hint?: ReactNode;
  actions?: ReactNode;
}) {
  return (
    <div className="section-head">
      <h3>{title}</h3>
      {hint ? <span className="hint">{hint}</span> : null}
      {actions}
    </div>
  );
}

export function StatusPill({
  tone,
  label,
  tooltip,
}: {
  tone: "neutral" | "success" | "warning" | "danger" | "info" | "primary";
  label: string;
  tooltip?: string;
}) {
  const pill = (
    <span className={`status ${tone}`}>
      <span className="status-dot" aria-hidden="true" />
      {label}
    </span>
  );
  return tooltip ? <Tooltip label={tooltip}>{pill}</Tooltip> : pill;
}

export function Notice({
  tone = "info",
  title,
  children,
  icon,
  actions,
}: {
  tone?: "info" | "success" | "warning" | "danger";
  title?: ReactNode;
  children?: ReactNode;
  icon?: ReactNode;
  actions?: ReactNode;
}) {
  return (
    <div className={`notice ${tone}`} role={tone === "danger" ? "alert" : "note"}>
      {icon}
      <div className="notice-body">
        {title ? <div className="notice-title">{title}</div> : null}
        {children}
        {actions ? (
          <div className="button-row" style={{ marginTop: 8 }}>
            {actions}
          </div>
        ) : null}
      </div>
    </div>
  );
}

export function KeyValueList({
  items,
  className,
}: {
  items: ReadonlyArray<{ term: ReactNode; value: ReactNode }>;
  className?: string;
}) {
  return (
    <dl className={`kv${className ? ` ${className}` : ""}`}>
      {items.map((item, index) => (
        <div key={index} style={{ display: "contents" }}>
          <dt>{item.term}</dt>
          <dd>{item.value}</dd>
        </div>
      ))}
    </dl>
  );
}

export function ProgressBar({
  percent,
  label,
  tone = "default",
}: {
  percent: number | null | undefined;
  label?: string;
  tone?: "default" | "warning";
}) {
  if (percent === null || percent === undefined) {
    return (
      <div className="progressline">
        <div
          className="progress indeterminate"
          role="progressbar"
          aria-label={label ?? "Progress"}
          aria-valuetext="Unknown"
        >
          <span />
        </div>
        <span className="num">—</span>
      </div>
    );
  }
  const bounded = Math.max(0, Math.min(100, percent));
  return (
    <div className="progressline">
      <div
        className={`progress${tone === "warning" ? " warning" : ""}`}
        role="progressbar"
        aria-label={label ?? "Progress"}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={bounded}
        aria-valuetext={`${percent}%`}
      >
        <span style={{ width: `${bounded}%` }} />
      </div>
      <span className="num">{percent}%</span>
    </div>
  );
}
