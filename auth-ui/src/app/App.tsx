import { Suspense, lazy } from "react";
import type { ReactNode } from "react";
import { BrowserRouter, Route, Routes } from "react-router";
import { AuthShell } from "./AuthShell";
import { RouteErrorBoundary } from "./RouteErrorBoundary";
import { LoginPage } from "../routes/LoginPage";
import { HomeRedirect } from "../routes/HomeRedirect";
import { LoadingState } from "../components/feedback";
import { CapabilitiesProvider } from "../features/capabilities/CapabilitiesProvider";
import { SessionProvider } from "../features/session/SessionProvider";
import { StepUpProvider } from "../features/step-up/StepUpProvider";

/**
 * Only the sign-in document is eagerly loaded: it is the cold entry point for
 * every anonymous browser. Account, recovery, device and share routes are split
 * so a recipient or a first-time visitor never downloads account-management
 * code. Each chunk is wrapped in a failure boundary that offers a reload.
 */
const ConfirmPage = lazy(() =>
  import("../routes/ConfirmPage").then((module) => ({ default: module.ConfirmPage })),
);
const RecoveryPage = lazy(() =>
  import("../routes/RecoveryPage").then((module) => ({ default: module.RecoveryPage })),
);
const RecoveryConfirmPage = lazy(() =>
  import("../routes/RecoveryConfirmPage").then((module) => ({
    default: module.RecoveryConfirmPage,
  })),
);
const BootstrapPage = lazy(() =>
  import("../routes/BootstrapPage").then((module) => ({
    default: module.BootstrapPage,
  })),
);
const InvitationPage = lazy(() =>
  import("../routes/InvitationPage").then((module) => ({
    default: module.InvitationPage,
  })),
);
const ContactVerifyPage = lazy(() =>
  import("../routes/ContactVerifyPage").then((module) => ({
    default: module.ContactVerifyPage,
  })),
);
const DevicePage = lazy(() =>
  import("../routes/DevicePage").then((module) => ({ default: module.DevicePage })),
);
const AccountLayout = lazy(() =>
  import("../components/AccountLayout").then((module) => ({
    default: module.AccountLayout,
  })),
);
const AccountOverviewPage = lazy(() =>
  import("../routes/AccountOverviewPage").then((module) => ({
    default: module.AccountOverviewPage,
  })),
);
const ContactsPage = lazy(() =>
  import("../routes/ContactsPage").then((module) => ({ default: module.ContactsPage })),
);
const IdentitiesPage = lazy(() =>
  import("../routes/IdentitiesPage").then((module) => ({
    default: module.IdentitiesPage,
  })),
);
const PasskeysPage = lazy(() =>
  import("../routes/PasskeysPage").then((module) => ({ default: module.PasskeysPage })),
);
const SessionsPage = lazy(() =>
  import("../routes/SessionsPage").then((module) => ({ default: module.SessionsPage })),
);
const AutomationPage = lazy(() =>
  import("../routes/AutomationPage").then((module) => ({
    default: module.AutomationPage,
  })),
);
const CompatibilityPage = lazy(() =>
  import("../routes/CompatibilityPage").then((module) => ({
    default: module.CompatibilityPage,
  })),
);
const NotFoundPage = lazy(() =>
  import("../routes/NotFoundPage").then((module) => ({
    default: module.NotFoundPage,
  })),
);
const SharePage = lazy(() =>
  import("../routes/SharePage").then((module) => ({ default: module.SharePage })),
);
const PublicProfilePage = lazy(() =>
  import("../routes/PublicProfilePage").then((module) => ({
    default: module.PublicProfilePage,
  })),
);

function RouteContent({ children }: { children: ReactNode }) {
  return (
    <RouteErrorBoundary>
      <Suspense fallback={<LoadingState label="Loading page…" />}>{children}</Suspense>
    </RouteErrorBoundary>
  );
}

export function AppRoutes() {
  return (
    <AuthShell>
      <RouteContent>
        <Routes>
          <Route path="/" element={<HomeRedirect />} />
          <Route path="/auth/login" element={<LoginPage />} />
          <Route path="/auth/magic-links/confirm" element={<ConfirmPage />} />
          <Route path="/auth/recovery" element={<RecoveryPage />} />
          <Route path="/auth/recovery/confirm" element={<RecoveryConfirmPage />} />
          <Route path="/auth/bootstrap" element={<BootstrapPage />} />
          <Route path="/auth/invite" element={<InvitationPage />} />
          <Route path="/auth/invite/:token" element={<InvitationPage />} />
          <Route path="/auth/contacts/verify" element={<ContactVerifyPage />} />
          <Route path="/auth/device" element={<DevicePage />} />
          <Route path="/auth/account" element={<AccountLayout />}>
            <Route index element={<AccountOverviewPage />} />
            <Route path="contacts" element={<ContactsPage />} />
            <Route path="identities" element={<IdentitiesPage />} />
            <Route path="passkeys" element={<PasskeysPage />} />
            <Route path="sessions" element={<SessionsPage />} />
            <Route path="automation" element={<AutomationPage />} />
            <Route path="compatibility" element={<CompatibilityPage />} />
          </Route>
          <Route path="*" element={<NotFoundPage />} />
        </Routes>
      </RouteContent>
    </AuthShell>
  );
}

export function App() {
  return (
    <BrowserRouter>
      <Routes>
        {/* Anonymous recipient surface: no session, capability or protected
            request is made for a public share link. */}
        <Route
          path="/auth/share/:token"
          element={
            <RouteContent>
              <SharePage />
            </RouteContent>
          }
        />
        {/* Anonymous public listener profile: no session, capability or protected
            request is made for a public profile URL. */}
        <Route
          path="/user/:identifier"
          element={
            <RouteContent>
              <PublicProfilePage />
            </RouteContent>
          }
        />
        <Route
          path="*"
          element={
            <CapabilitiesProvider>
              <SessionProvider>
                <StepUpProvider>
                  <AppRoutes />
                </StepUpProvider>
              </SessionProvider>
            </CapabilitiesProvider>
          }
        />
      </Routes>
    </BrowserRouter>
  );
}
