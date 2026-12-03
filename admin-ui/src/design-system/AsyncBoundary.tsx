import type { ReactNode } from "react";
import {
  IconAlertTriangle,
  IconArchive,
  IconLock,
  IconRefresh,
  IconSearch,
} from "@tabler/icons-react";
import type { ApiError } from "../api/errors";
import {
  describeApiError,
  isRateLimited,
  isReauthenticationRequired,
} from "../api/errors";
import type { ResourceStatus } from "../shared/useApiResource";
import { Button, LinkButton } from "./Button";
import { Notice } from "./layout";

function StateBlock({
  tone,
  icon,
  title,
  children,
  actions,
}: {
  tone: "error" | "forbidden" | "empty";
  icon: ReactNode;
  title: string;
  children?: ReactNode;
  actions?: ReactNode;
}) {
  return (
    <div className={`state-block ${tone}`}>
      <div className="state-icon" aria-hidden="true">
        {icon}
      </div>
      <h2>{title}</h2>
      <div className="state-body">{children}</div>
      {actions ? <div className="state-actions">{actions}</div> : null}
    </div>
  );
}

export function EmptyState({
  title = "No results",
  children,
  actions,
}: {
  title?: string;
  children?: ReactNode;
  actions?: ReactNode;
}) {
  return (
    <StateBlock
      tone="empty"
      icon={<IconArchive size={20} />}
      title={title}
      actions={actions}
    >
      {children}
    </StateBlock>
  );
}

export function ForbiddenState({
  capability,
  children,
  retry,
}: {
  capability?: string;
  children?: ReactNode;
  retry?: () => void;
}) {
  return (
    <StateBlock
      tone="forbidden"
      icon={<IconLock size={20} />}
      title="Access restricted"
      actions={
        retry ? (
          <Button icon={<IconRefresh size={15} />} onClick={retry}>
            Check again
          </Button>
        ) : undefined
      }
    >
      {children ?? (
        <>
          The server denied this view. Your authenticated account may lack the required
          capability
          {capability ? (
            <>
              {" "}
              <code className="code-inline">{capability}</code>
            </>
          ) : null}
          . This is a permission boundary, not an empty result, and no data is shown.
        </>
      )}
    </StateBlock>
  );
}

export function ErrorState({
  error,
  onRetry,
  stale = false,
}: {
  error: ApiError | null;
  onRetry?: () => void;
  stale?: boolean;
}) {
  const described = describeApiError(error);
  const cooldown = isRateLimited(error);
  return (
    <StateBlock
      tone="error"
      icon={<IconAlertTriangle size={20} />}
      title={described.title}
      actions={
        onRetry && described.retryable && !cooldown ? (
          <Button icon={<IconRefresh size={15} />} onClick={onRetry}>
            Retry read
          </Button>
        ) : undefined
      }
    >
      {described.detail}
      {cooldown ? (
        <div style={{ marginTop: 8 }}>
          Respect the server cooldown; this page will not retry automatically.
        </div>
      ) : null}
      <div className="error-details">
        {error?.status ? <div>HTTP {error.status}</div> : null}
        {error?.code ? <div>Code: {error.code}</div> : null}
        {error?.requestId ? <div>Request id: {error.requestId}</div> : null}
        {error?.validation?.length ? (
          <div>{error.validation.slice(0, 3).join("; ")}</div>
        ) : null}
        {stale ? (
          <div>A previously loaded view is retained and labeled stale.</div>
        ) : null}
      </div>
    </StateBlock>
  );
}

export function LoadingBlock({ label = "Loading data" }: { label?: string }) {
  return (
    <div className="state-block" role="status" aria-live="polite">
      <div className="skeleton" style={{ width: 180, margin: "0 auto 12px" }} />
      <div className="skeleton" style={{ width: 260, margin: "0 auto" }} />
      <p style={{ marginTop: 12 }}>{label}…</p>
    </div>
  );
}

export function StaleNotice({
  message,
  onRetry,
}: {
  message: string;
  onRetry?: () => void;
}) {
  return (
    <div className="stale-banner" role="status">
      <IconAlertTriangle size={16} aria-hidden="true" />
      <span className="grow">{message}</span>
      {onRetry ? (
        <Button
          compact
          variant="ghost"
          icon={<IconRefresh size={14} />}
          onClick={onRetry}
          aria-label="Retry stale read"
        />
      ) : null}
    </div>
  );
}

/**
 * Uniform read-state rendering. The caller supplies the ready view only; this
 * boundary owns loading, permission, not-found, error, stale and empty handling
 * so every route behaves consistently.
 */
export function AsyncBoundary({
  status,
  error,
  data,
  onRetry,
  children,
  loadingLabel,
  isEmpty,
  emptyTitle,
  emptyBody,
  emptyActions,
  forbiddenCapability,
  stale,
  updatedAt,
}: {
  status: ResourceStatus;
  error: ApiError | null;
  data: unknown;
  onRetry: () => void;
  children: ReactNode;
  loadingLabel?: string;
  isEmpty?: boolean;
  emptyTitle?: string;
  emptyBody?: ReactNode;
  emptyActions?: ReactNode;
  forbiddenCapability?: string;
  stale?: boolean;
  updatedAt?: number | null;
}) {
  if (status === "loading" && data === null)
    return <LoadingBlock label={loadingLabel} />;
  if (status === "forbidden") {
    return <ForbiddenState capability={forbiddenCapability} retry={onRetry} />;
  }
  if (status === "notFound") {
    return (
      <StateBlock
        tone="error"
        icon={<IconSearch size={20} />}
        title="Record not found"
        actions={
          <LinkButton to=".." relative="path">
            Go back
          </LinkButton>
        }
      >
        The requested record does not exist, was removed, or the identifier is not
        valid.
      </StateBlock>
    );
  }
  if (status === "unauthenticated") {
    return (
      <Notice tone="warning" title="Your session expired">
        <p>
          The administration boundary is replacing this page with the Melodee Auth UI.
          You will return to this destination after signing in. No action was performed
          automatically.
        </p>
      </Notice>
    );
  }
  if (status === "error" && data === null) {
    return <ErrorState error={error} onRetry={onRetry} />;
  }
  if (isEmpty) {
    return (
      <>
        {stale ? (
          <StaleNotice
            message="Showing a previous result; the latest refresh failed."
            onRetry={onRetry}
          />
        ) : null}
        <EmptyState title={emptyTitle} actions={emptyActions}>
          {emptyBody}
        </EmptyState>
      </>
    );
  }
  return (
    <>
      {stale ? (
        <StaleNotice
          message={`Showing the last successful read${updatedAt ? ` from ${new Date(updatedAt).toLocaleTimeString()}` : ""}. The latest refresh failed.`}
          onRetry={onRetry}
        />
      ) : null}
      {children}
    </>
  );
}

/** Inline mutation failure with the stable error category and a re-read action.
 * It never assumes success and never retries automatically. */
export function MutationError({
  error,
  onReRead,
  onReauthenticate,
  title,
}: {
  error: ApiError | null;
  onReRead?: () => void;
  /** Hand off to the Auth UI for a recent-auth step-up, preserving caller state. */
  onReauthenticate?: () => void;
  title?: string;
}) {
  if (!error) return null;
  const reauthenticationRequired = isReauthenticationRequired(error);
  const described = reauthenticationRequired
    ? {
        title: "Confirm your identity to continue",
        detail:
          "This is a sensitive action and the server requires a recent sign-in. " +
          "Confirm with a passkey or an email link in the Melodee Auth UI, then " +
          "return here to finish the action. Nothing was changed.",
      }
    : describeApiError(error);
  const unknown = error.kind === "network" && error.code === "outcome_unknown";
  return (
    <Notice
      tone={error.status === 409 || error.status === 412 ? "warning" : "danger"}
      icon={<IconAlertTriangle size={16} />}
      title={title ?? described.title}
      actions={
        reauthenticationRequired && onReauthenticate ? (
          <Button icon={<IconRefresh size={14} />} onClick={onReauthenticate}>
            Confirm it&apos;s you
          </Button>
        ) : onReRead ? (
          <Button icon={<IconRefresh size={14} />} onClick={onReRead}>
            Re-read current values
          </Button>
        ) : undefined
      }
    >
      <p>{described.detail}</p>
      {unknown ? (
        <p>
          The request may or may not have been accepted. The UI has not assumed success.
          Re-read before deciding whether to submit again.
        </p>
      ) : null}
      {error.requestId ? (
        <div className="error-details">Request id: {error.requestId}</div>
      ) : null}
      {error.code ? <div className="error-details">Code: {error.code}</div> : null}
    </Notice>
  );
}
