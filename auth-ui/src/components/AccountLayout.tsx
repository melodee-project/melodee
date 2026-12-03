import { useEffect } from "react";
import { Alert, Anchor, Box, Button, Group, Stack, Text } from "@mantine/core";
import { Link, Outlet, useLocation } from "react-router";
import { useSignOut } from "../features/auth/useSignOut";
import { useSession } from "../features/session/useSession";
import { safeContinuation } from "../api/continuation";
import { ErrorState, LoadingState, SignInRequired } from "./feedback";

const LINKS = [
  { to: "/auth/account", label: "Overview" },
  { to: "/auth/account/contacts", label: "Contacts" },
  { to: "/auth/account/identities", label: "Linked identities" },
  { to: "/auth/account/passkeys", label: "Passkeys" },
  { to: "/auth/account/sessions", label: "Sessions" },
  { to: "/auth/account/automation", label: "Automation credentials" },
  { to: "/auth/account/compatibility", label: "Compatibility" },
] as const;

/**
 * The session boundary for the account area. The account tabs, Sign out control
 * and every account-resource read sit behind one validated session check, so an
 * anonymous visitor sees a sign-in explanation only — never account navigation,
 * a stray Sign out button or partially loaded private content.
 */
export function AccountLayout() {
  const location = useLocation();
  const session = useSession();
  const ensureChecked = session.ensureChecked;
  const { busy, error, signOut } = useSignOut();
  // Account routes are exact allowlisted paths; the shared contract drops query
  // strings on Auth UI destinations, so continuation is derived from the path.
  const continuation = safeContinuation(location.pathname) ?? "/auth/account";

  useEffect(() => {
    void ensureChecked();
  }, [ensureChecked]);

  if (session.state.status === "unknown") {
    if (session.checkError) {
      return (
        <ErrorState
          title="Your session could not be checked"
          message="Melodee could not confirm whether this browser has a session. No account data was loaded."
          onRetry={session.retryCheck}
        />
      );
    }
    return <LoadingState label="Checking your session…" />;
  }

  if (session.state.status !== "authenticated") {
    return (
      <Stack gap="md">
        <SignInRequired continuation={continuation} />
        {error && (
          <Alert color="red" role="alert">
            <Stack gap="sm">
              <Text size="sm">{error}</Text>
              <Group>
                <Button
                  size="xs"
                  variant="light"
                  loading={busy}
                  onClick={() => void signOut()}
                >
                  Retry server sign-out
                </Button>
              </Group>
            </Stack>
          </Alert>
        )}
      </Stack>
    );
  }

  return (
    <Stack gap="lg">
      <Box component="nav" aria-label="Account sections">
        <Group gap="xs" wrap="wrap" className="account-nav">
          {LINKS.map((link) => {
            const active = location.pathname === link.to;
            return (
              <Anchor
                key={link.to}
                component={Link}
                to={link.to}
                size="sm"
                underline="never"
                aria-current={active ? "page" : undefined}
                className={active ? "account-nav-link is-active" : "account-nav-link"}
              >
                {link.label}
              </Anchor>
            );
          })}
        </Group>
      </Box>

      {error && (
        <Alert color="red" role="alert">
          <Stack gap="sm">
            <Text size="sm">{error}</Text>
            <Group>
              <Button
                size="xs"
                variant="light"
                loading={busy}
                onClick={() => void signOut()}
              >
                Retry server sign-out
              </Button>
            </Group>
          </Stack>
        </Alert>
      )}

      <Outlet />

      <Group justify="space-between" align="center" wrap="wrap">
        <Anchor component={Link} to="/auth/device" size="sm">
          Approve a device
        </Anchor>
        <Button
          variant="subtle"
          size="compact-sm"
          loading={busy}
          onClick={() => void signOut()}
        >
          Sign out
        </Button>
      </Group>
    </Stack>
  );
}
