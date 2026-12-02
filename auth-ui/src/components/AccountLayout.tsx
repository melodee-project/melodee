import { Anchor, Box, Button, Group, Stack, Text } from "@mantine/core";
import { Link, Outlet, useLocation } from "react-router";
import { useSignOut } from "../features/auth/useSignOut";

const LINKS = [
  { to: "/auth/account", label: "Overview" },
  { to: "/auth/account/contacts", label: "Contacts" },
  { to: "/auth/account/identities", label: "Linked identities" },
  { to: "/auth/account/passkeys", label: "Passkeys" },
  { to: "/auth/account/sessions", label: "Sessions" },
  { to: "/auth/account/automation", label: "Automation credentials" },
  { to: "/auth/account/compatibility", label: "Compatibility" },
] as const;

export function AccountLayout() {
  const location = useLocation();
  const { busy, error, signOut } = useSignOut();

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
        <Text role="alert" c="red" size="sm">
          {error}
        </Text>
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
