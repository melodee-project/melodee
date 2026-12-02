import { BrowserRouter, Route, Routes } from "react-router";
import { AuthShell } from "./AuthShell";
import { LoginPage } from "../routes/LoginPage";
import { ConfirmPage } from "../routes/ConfirmPage";
import { RecoveryPage } from "../routes/RecoveryPage";
import { RecoveryConfirmPage } from "../routes/RecoveryConfirmPage";
import { BootstrapPage } from "../routes/BootstrapPage";
import { ContactVerifyPage } from "../routes/ContactVerifyPage";
import { DevicePage } from "../routes/DevicePage";
import { AccountLayout } from "../components/AccountLayout";
import { AccountOverviewPage } from "../routes/AccountOverviewPage";
import { ContactsPage } from "../routes/ContactsPage";
import { IdentitiesPage } from "../routes/IdentitiesPage";
import { PasskeysPage } from "../routes/PasskeysPage";
import { SessionsPage } from "../routes/SessionsPage";
import { AutomationPage } from "../routes/AutomationPage";
import { CompatibilityPage } from "../routes/CompatibilityPage";
import { NotFoundPage } from "../routes/NotFoundPage";
import { HomeRedirect } from "../routes/HomeRedirect";
import { CapabilitiesProvider } from "../features/capabilities/CapabilitiesProvider";
import { SessionProvider } from "../features/session/SessionProvider";
import { StepUpProvider } from "../features/step-up/StepUpProvider";

export function AppRoutes() {
  return (
    <AuthShell>
      <Routes>
        <Route path="/" element={<HomeRedirect />} />
        <Route path="/auth/login" element={<LoginPage />} />
        <Route path="/auth/magic-links/confirm" element={<ConfirmPage />} />
        <Route path="/auth/recovery" element={<RecoveryPage />} />
        <Route path="/auth/recovery/confirm" element={<RecoveryConfirmPage />} />
        <Route path="/auth/bootstrap" element={<BootstrapPage />} />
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
    </AuthShell>
  );
}

export function App() {
  return (
    <BrowserRouter>
      <CapabilitiesProvider>
        <SessionProvider>
          <StepUpProvider>
            <AppRoutes />
          </StepUpProvider>
        </SessionProvider>
      </CapabilitiesProvider>
    </BrowserRouter>
  );
}
