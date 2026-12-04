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
  IconUser,
} from "@tabler/icons-react";
import { Button } from "../design-system/Button";
import { AppShell } from "./AppShell";
import { authBootstrapUrl, authLoginUrl, authUi } from "./auth-ui";
import { useSession } from "../features/session/SessionProvider";
import { useAdminAccess } from "../features/access/access-context";
import { describeApiError } from "../api/errors";
import type { Principal } from "../api/types";
import { adminContinuation, currentReturnTo } from "../shared/return-to";
import {
  pathRequirement,
  satisfiesRequirement,
  type PathRequirement,
} from "./navigation";
import { CAPABILITY_LABELS } from "../shared/status";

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
        <strong>Melodee</strong>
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

/** Which identity the server saw, and what it is allowed to do. A denial that
 * names no account forces the operator to sign out and guess; this reports the
 * single principal response the decision was made from. */
function SignedInAsPanel({
  principal,
  checkedAt,
}: {
  principal: Principal | null;
  checkedAt: number | null;
}) {
  const automation = principal?.automationScopes ?? null;
  const capabilities = principal?.capabilities ?? [];
  const list = (values: readonly string[]) =>
    values.map((value, index) => (
      <span key={value}>
        {index > 0 ? ", " : ""}
        <code className="code-inline">{value}</code>
      </span>
    ));

  return (
    <div className="notice info">
      <IconUser size={18} aria-hidden="true" />
      <div className="notice-body">
        <div className="notice-title">Signed in as</div>
        {principal ? (
          <>
            <p>
              <strong>{principal.displayName}</strong>
              <br />
              <span className="mono-value">{principal.accountId}</span>
            </p>
            <p>
              {automation !== null ? (
                <>
                  This session used an automation credential
                  {automation.length > 0 ? <> scoped {list(automation)}</> : null}; an
                  automation credential cannot administer Melodee.
                </>
              ) : capabilities.length === 0 ? (
                <>The server granted this account no administration capability.</>
              ) : (
                <>Server-granted administration capability: {list(capabilities)}.</>
              )}
            </p>
          </>
        ) : (
          <p>
            The server returned no identity for this session, so administration cannot
            confirm which account is signed in.
          </p>
        )}
        {checkedAt !== null ? (
          <p className="standalone-fineprint">
            Checked {new Date(checkedAt).toLocaleString()}
          </p>
        ) : null}
      </div>
    </div>
  );
}

/** State 4: authenticated but not authorized for administration. */
export function AccessDeniedScreen({ returnTo }: { returnTo: string }) {
  const session = useSession();
  const access = useAdminAccess();
  const [switching, setSwitching] = useState(false);
  const automation = access.principal?.automationScopes ?? null;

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
        {automation === null ? (
          <>
            Your Melodee account is signed in, but it does not have access to the
            administration application. Ask a Melodee administrator to grant the
            appropriate access, then check again.
          </>
        ) : (
          <>
            This session authenticated with an automation credential, which can call the
            API but cannot administer Melodee. Sign in as a person account that holds
            administration access, then check again.
          </>
        )}
      </p>
      <SignedInAsPanel principal={access.principal} checkedAt={access.checkedAt} />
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

/** State 4b: the account is authorized for administration, but this direct
 * route needs a capability it does not hold. The standalone view replaces the
 * document shell so no protected page read starts and no stale content shows. */
export function RouteAccessDeniedScreen({
  requirement,
  returnTo,
}: {
  requirement: PathRequirement;
  returnTo: string;
}) {
  const access = useAdminAccess();
  const missing = requirement.allOf.filter(
    (capability) => access.capabilities[capability] !== "granted",
  );
  const names = missing.length > 0 ? missing : [...requirement.allOf];
  return (
    <StandaloneShell title="Access restricted">
      <p className="standalone-lede">
        Your Melodee account is signed in, but it does not hold the capability this page
        requires. No page data was requested or loaded.
      </p>
      <SignedInAsPanel principal={access.principal} checkedAt={access.checkedAt} />
      <div className="notice info" role="status">
        <IconShieldLock size={18} aria-hidden="true" />
        <div className="notice-body">
          <div className="notice-title">Effective authority</div>
          <p>
            {names.length === 0 ? (
              <>The server did not report any administration capability.</>
            ) : (
              <>
                Required{" "}
                {names.map((capability, index) => (
                  <span key={capability}>
                    {index > 0 ? ", " : ""}
                    <code className="code-inline">{capability}</code> (
                    {CAPABILITY_LABELS[capability] ?? capability})
                  </span>
                ))}
                . The server enforces this boundary independently.
              </>
            )}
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
        <a className="btn" href={adminContinuation("/")}>
          Go to the dashboard
        </a>
      </div>
      <p className="standalone-fineprint">
        Ask a Melodee administrator to grant the capability, then return to{" "}
        <span className="mono-value">{adminContinuation(returnTo)}</span>.
      </p>
    </StandaloneShell>
  );
}

/** State 2b: sign-out ran but the server revocation could not be confirmed. */
export function SignOutUnconfirmedScreen({ error }: { error: unknown }) {
  const session = useSession();
  const [busy, setBusy] = useState(false);
  const described = describeApiError(error);
  const retry = async () => {
    if (busy) return;
    setBusy(true);
    try {
      await session.signOut();
    } finally {
      setBusy(false);
    }
  };
  return (
    <StandaloneShell title="Sign-out could not be confirmed">
      <p className="standalone-lede">
        Private administration content has been cleared from this browser and from other
        Melodee tabs. Melodee could not confirm that the server ended this session, so
        it does not claim that the session was revoked.
      </p>
      <div className="notice danger" role="alert">
        <IconAlertTriangle size={18} aria-hidden="true" />
        <div className="notice-body">
          <div className="notice-title">{described.title}</div>
          <p>{described.detail}</p>
        </div>
      </div>
      <div className="button-row standalone-actions">
        <Button
          variant="primary"
          icon={<IconRefresh size={15} />}
          pending={busy}
          onClick={() => void retry()}
        >
          Retry server sign-out
        </Button>
        <a className="btn" href={authLoginUrl("/admin/")}>
          Continue to sign-in
          <IconExternalLink size={14} aria-hidden="true" />
        </a>
      </div>
      <p className="standalone-fineprint">
        Retrying completes server-side sign-out when the API is reachable. Until it is
        confirmed, treat this browser as possibly still signed in.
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
    if (session.signOutUnconfirmed) {
      return <SignOutUnconfirmedScreen error={session.signOutError} />;
    }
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

  const requirement = pathRequirement(location.pathname);
  if (!satisfiesRequirement(access.capabilities, requirement)) {
    return <RouteAccessDeniedScreen requirement={requirement} returnTo={returnTo} />;
  }

  return <AppShell />;
}
