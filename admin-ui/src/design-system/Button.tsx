import type { ButtonHTMLAttributes, ReactNode } from "react";
import { Link, type LinkProps } from "react-router";
import { Loader, Tooltip } from "@mantine/core";

type Variant = "primary" | "secondary" | "danger" | "ghost";

function classes(variant: Variant, extra?: string): string {
  const base =
    variant === "primary"
      ? "btn primary"
      : variant === "danger"
        ? "btn danger"
        : variant === "ghost"
          ? "btn ghost"
          : "btn";
  return extra ? `${base} ${extra}` : base;
}

export type ButtonProps = {
  variant?: Variant;
  icon?: ReactNode;
  pending?: boolean;
  /** Smaller padding while preserving a text label. */
  compact?: boolean;
  /** Square icon-only control; requires an accessible name or label. */
  iconOnly?: boolean;
  fullWidth?: boolean;
} & ButtonHTMLAttributes<HTMLButtonElement>;

export function Button({
  variant = "secondary",
  icon,
  pending = false,
  compact = false,
  iconOnly = false,
  fullWidth = false,
  className,
  children,
  disabled,
  type = "button",
  ...rest
}: ButtonProps) {
  const pendingLabel = pending ? "is-pending" : "";
  return (
    <button
      {...rest}
      type={type}
      className={[
        classes(variant, iconOnly ? "icon" : compact ? "compact" : ""),
        pendingLabel,
        className,
      ]
        .filter(Boolean)
        .join(" ")}
      disabled={disabled || pending}
      aria-busy={pending || undefined}
      style={fullWidth ? { width: "100%", justifyContent: "center" } : rest.style}
    >
      {pending ? <Loader size={14} color="currentColor" /> : icon}
      {!iconOnly && children}
    </button>
  );
}

export type LinkButtonProps = {
  variant?: Variant;
  icon?: ReactNode;
  children?: ReactNode;
  external?: boolean;
} & LinkProps;

export function LinkButton({
  variant = "secondary",
  icon,
  children,
  external = false,
  className,
  ...rest
}: LinkButtonProps) {
  if (external) {
    const href = String(rest.to);
    return (
      <a
        className={classes(variant, className)}
        href={href}
        rel="noreferrer noopener"
        target="_blank"
      >
        {icon}
        {children}
      </a>
    );
  }
  return (
    <Link {...rest} className={classes(variant, className)}>
      {icon}
      {children}
    </Link>
  );
}

export function IconButton({
  label,
  variant = "ghost",
  icon,
  pending = false,
  ...rest
}: {
  label: string;
  variant?: Variant;
  icon: ReactNode;
  pending?: boolean;
} & ButtonHTMLAttributes<HTMLButtonElement>) {
  const button = (
    <button
      {...rest}
      type="button"
      aria-label={label}
      className={classes(variant, "icon")}
      disabled={rest.disabled || pending}
      aria-busy={pending || undefined}
    >
      {pending ? <Loader size={14} color="currentColor" /> : icon}
    </button>
  );
  return (
    <Tooltip label={label} withArrow>
      <span style={{ display: "inline-flex" }}>{button}</span>
    </Tooltip>
  );
}
