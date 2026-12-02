import { useEffect, useState, type ReactNode } from "react";
import { useLocation } from "react-router";
import { Loader } from "@mantine/core";
import {
  IconAlertTriangle,
  IconArrowRight,
  IconExternalLink,
  IconLogout,
  IconRefresh,
  IconShieldLock,
} from "@tabler/icons-react";
import { Button } from "../design-system/Button";
import { AppShell } from "./AppShell";
import { authBootstrapUrl, authLoginUrl, authUi } from "./auth-ui";
import { useSession } from "../features/session/SessionProvider";
import { useAdminAccess } from "../features/access/access-context";
import { describeApiError } from "../api/errors";
import { adminContinuation, currentReturnTo } from "../shared/return-to";

function BrandMark({ subtitle }: { subtitle: string }) {
  return (
    <div className="standalone-brand" aria-label="Melodee Administration">
      <img
        src={`${import.meta.env.BASE_URL}brand/melodee-circular-badge.webp`}
        alt=""
        width={44}
        height={44}
      />
      <div>
        <strong>melodee-admin-ui</strong>
        <small>{subtitle}</small>
      </div>
    </div>
  );
}

function StandaloneShell({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="standalone">
      <header className="standalone-header">
        <BrandMark subtitle="Music Server Administration" />
      </header>
      <main className="standalone-main">
        <section className="panel standalone-panel" aria-labelledby="standalone-title">
          <div className="panel-body">
            <h1 id="standalone-title" className="standalone-title">
              {title}
            </h1>
            {children}
          </div>
        </section>
      </main>
      <footer className="standalone-footer">
        <span>Melodee administration</span>
      </footer>
    </div>
  );
}

/** State 1: only a branded loading screen. No shell, navigation or page data. */
export function AuthLoadingScreen({
  label = "Verifying your session",
}: {
  label?: string;
}) {
  return (
    <div className="standalone standalone-loading">
      <header className="standalone-header">
        <BrandMark subtitle="Music Server Administration" />
      </header>
      <main
        className="standalone-main"
        role="status"
        aria-live="polite"
        aria-busy="true"
      >
        <div className="loading-card">
          <Loader size="sm" color="var(--primary)" />
          <div>
            <strong>{label}</strong>
            <p>This should only take a moment.</p>
          </div>
        </div>
      </main>
    </div>
  );
}

/** State 2: anonymous. The browser is replaced with the dedicated Auth UI
 * immediately; no button and no administration shell are rendered. */
export function AuthRedirectScreen({ target }: { target: string }) {
  useEffect(() => {
    // Let the branded handoff paint before the document navigation starts. The
    // user never has to act; this only avoids a blank frame. The cleanup makes
    // the effect safe under React StrictMode's development double-invoke.
    const timer = window.setTimeout(() => window.location.replace(target), 200);
    return () => window.clearTimeout(timer);
  }, [target]);

  return (
    <StandaloneShell title="Taking you to secure sign-in">
      <p className="standalone-lede">
        Melodee administration uses the dedicated Melodee sign-in service. You will be
        returned to the page you requested after you sign in.
      </p>
      <div className="standalone-status" role="status" aria-live="polite">
        <Loader size="xs" color="var(--primary)" />
        <span>Redirecting…</span>
      </div>
      <p className="standalone-fineprint">
        If nothing happens,{" "}
        <a href={target} className="text-link">
          continue to secure sign-in
          <IconArrowRight size={14} aria-hidden="true" />
        </a>
        .
      </p>
    </StandaloneShell>
  );
}

/** State 4: authenticated but not authorized for administration. */
export function AccessDeniedScreen({ returnTo }: { returnTo: string }) {
  const session = useSession();
  const access = useAdminAccess();
  const [switching, setSwitching] = useState(false);

  const switchAccount = async () => {
    if (switching) return;
    setSwitching(true);
    try {
      await session.signOut();
    } finally {
      setSwitching(false);
    }
  };

  return (
    <StandaloneShell title="Administration access is not enabled">
      <p className="standalone-lede">
        Your Melodee account is signed in, but it does not have access to the
        administration application. Ask a Melodee administrator to grant the appropriate
        access, then check again.
      </p>
      <div className="notice info" role="status">
        <IconShieldLock size={18} aria-hidden="true" />
        <div className="notice-body">
          <div className="notice-title">No administration data was loaded</div>
          <p>
            The administration application stays closed until the server confirms access
            for this account.
          </p>
        </div>
      </div>
      <div className="button-row standalone-actions">
        <Button
          variant="primary"
          icon={<IconRefresh size={15} />}
          onClick={access.retry}
        >
          Check access again
        </Button>
        <a className="btn" href={`${authUi.account}`}>
          Open Melodee account
          <IconExternalLink size={14} aria-hidden="true" />
        </a>
        <Button
          icon={<IconLogout size={15} />}
          pending={switching}
          onClick={() => void switchAccount()}
        >
          Sign out and switch account
        </Button>
      </div>
      <p className="standalone-fineprint">
        After signing in with an administrator account, return to{" "}
        <span className="mono-value">{adminContinuation(returnTo)}</span>.
      </p>
    </StandaloneShell>
  );
}

/** State 5: the API cannot be reached or cannot confirm the session. */
export function ServiceUnavailableScreen({
  error,
  onRetry,
}: {
  error: unknown;
  onRetry: () => void;
}) {
  const described = describeApiError(error);
  return (
    <StandaloneShell title="Administration is temporarily unavailable">
      <p className="standalone-lede">
        Melodee could not verify your session, or the administration service is not
        responding. No administration page has been loaded.
      </p>
      <div className="notice danger" role="alert">
        <IconAlertTriangle size={18} aria-hidden="true" />
        <div className="notice-body">
          <div className="notice-title">{described.title}</div>
          <p>{described.detail}</p>
        </div>
      </div>
      <div className="button-row standalone-actions">
        <Button variant="primary" icon={<IconRefresh size={15} />} onClick={onRetry}>
          Retry connection
        </Button>
        <a className="btn" href={`${authUi.account}`}>
          Open Melodee account
          <IconExternalLink size={14} aria-hidden="true" />
        </a>
      </div>
      <p className="standalone-fineprint">
        Your browser session has not been changed. If the service is still unavailable,
        contact the Melodee server operator.
      </p>
    </StandaloneShell>
  );
}

/**
 * Central authentication boundary above the entire administration layout.
 * Nothing administrative — header, navigation, quick actions or page data — is
 * rendered until the API has confirmed both the session and administrative
 * authorization.
 */
export function AuthBoundary() {
  const session = useSession();
  const access = useAdminAccess();
  const location = useLocation();
  const returnTo = currentReturnTo(location.pathname, location.search);
  const continuation = adminContinuation(returnTo);

  if (session.state === "checking") {
    return <AuthLoadingScreen label="Verifying your session" />;
  }

  if (session.state === "unavailable") {
    return <ServiceUnavailableScreen error={session.error} onRetry={session.retry} />;
  }

  if (session.state === "anonymous") {
    if (!session.authCapabilitiesChecked) {
      return <AuthLoadingScreen label="Preparing secure sign-in" />;
    }
    const bootstrap = session.authCapabilities?.bootstrap;
    const target =
      bootstrap === "pending" || bootstrap === "uninitialized"
        ? authBootstrapUrl(continuation)
        : authLoginUrl(continuation);
    return <AuthRedirectScreen target={target} />;
  }

  if (access.state === "checking" || access.state === "anonymous") {
    return <AuthLoadingScreen label="Checking administration access" />;
  }

  if (access.state === "unavailable") {
    return <ServiceUnavailableScreen error={access.error} onRetry={access.retry} />;
  }

  if (access.state === "unauthorized") {
    return <AccessDeniedScreen returnTo={returnTo} />;
  }

  return <AppShell />;
}
