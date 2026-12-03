import {
  Alert,
  Anchor,
  Badge,
  Group,
  List,
  Paper,
  SimpleGrid,
  Stack,
  Text,
  ThemeIcon,
  Title,
} from "@mantine/core";
import { Link, useSearchParams } from "react-router";
import { listContacts, listIdentities, listSessions } from "../api/account";
import { listPasskeys } from "../api/passkeys";
import { useSessionResource } from "../features/session/useSessionResource";
import { SignInReadinessPanel } from "../features/account/SignInReadinessPanel";
import { ErrorState, LoadingState, SignInRequired } from "../components/feedback";

interface Overview {
  contacts: Awaited<ReturnType<typeof listContacts>>;
  identities: Awaited<ReturnType<typeof listIdentities>>;
  passkeys: Awaited<ReturnType<typeof listPasskeys>>;
  sessions: Awaited<ReturnType<typeof listSessions>>;
}

function noticeText(params: URLSearchParams): string | null {
  if (params.get("google") === "signedin") {
    return "You are signed in with Google. Manage linked identities or add a backup sign-in method.";
  }
  if (params.get("recovered") === "1") {
    return "Account recovery completed. Every previous session was revoked and this browser has a fresh session. Add a backup sign-in method now.";
  }
  if (params.get("bootstrap") === "1") {
    return "Installation bootstrap completed. Add a verified contact or passkey before signing out.";
  }
  return null;
}

export function AccountOverviewPage() {
  const [params] = useSearchParams();
  const resource = useSessionResource<Overview>(async (signal) => {
    const [contacts, identities, passkeys, sessions] = await Promise.all([
      listContacts(signal),
      listIdentities(signal),
      listPasskeys(signal),
      listSessions(signal),
    ]);
    return { contacts, identities, passkeys, sessions };
  });
  const notice = noticeText(params);

  if (resource.status === "loading") {
    return <LoadingState label="Loading your account…" />;
  }
  if (resource.status === "needsSignIn") {
    return <SignInRequired continuation="/auth/account" />;
  }
  if (resource.status === "error" || !resource.data) {
    return (
      <ErrorState
        message="Your account details could not be loaded."
        onRetry={resource.reload}
      />
    );
  }

  const { contacts, identities, passkeys, sessions } = resource.data;
  const verifiedContacts = contacts.filter((contact) => contact.verified);
  const currentSession = sessions.find((session) => session.current);
  const methodCount = verifiedContacts.length + passkeys.length + identities.length;

  return (
    <Stack gap="lg">
      <div>
        <Title order={2}>Your account</Title>
        <Text c="dimmed" mt={4}>
          Melodee keeps this account independent of any single sign-in method. Review
          what can sign in and revoke anything you do not recognise.
        </Text>
      </div>

      {notice && (
        <Alert color="teal" role="status">
          {notice}
        </Alert>
      )}

      {methodCount === 0 && (
        <Alert color="yellow" role="alert">
          This account has no verified contact, passkey or linked identity. Add at least
          one now so you can sign in again later.
        </Alert>
      )}

      <SignInReadinessPanel
        verifiedContacts={verifiedContacts.length}
        passkeys={passkeys.length}
        identities={identities.length}
      />

      <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="md">
        <Paper withBorder p="md" component="section" aria-labelledby="methods-heading">
          <Stack gap="xs">
            <Group justify="space-between">
              <Title order={3} size="h4" id="methods-heading">
                Sign-in methods
              </Title>
              <Badge variant="light">{methodCount}</Badge>
            </Group>
            <List size="sm" spacing={6}>
              <List.Item>
                <strong>{verifiedContacts.length}</strong> verified{" "}
                {verifiedContacts.length === 1 ? "email address" : "email addresses"}
                {verifiedContacts.length === 0 && " (sign-in by email unavailable)"}
              </List.Item>
              <List.Item>
                <strong>{passkeys.length}</strong>{" "}
                {passkeys.length === 1 ? "passkey" : "passkeys"} registered
              </List.Item>
              <List.Item>
                <strong>{identities.length}</strong> linked{" "}
                {identities.length === 1 ? "identity" : "identities"}
              </List.Item>
            </List>
            <Group gap="md">
              <Anchor component={Link} to="/auth/account/contacts" size="sm">
                Manage contacts
              </Anchor>
              <Anchor component={Link} to="/auth/account/passkeys" size="sm">
                Manage passkeys
              </Anchor>
            </Group>
          </Stack>
        </Paper>

        <Paper withBorder p="md" component="section" aria-labelledby="sessions-heading">
          <Stack gap="xs">
            <Group justify="space-between">
              <Title order={3} size="h4" id="sessions-heading">
                Sessions
              </Title>
              <Badge variant="light">{sessions.length}</Badge>
            </Group>
            <Text size="sm">
              {currentSession
                ? `This browser is signed in with ${currentSession.method}.`
                : "The server did not mark a current session."}
            </Text>
            <Text size="sm" c="dimmed">
              Sessions are interactive browser or native logins. Automation credentials
              are separate and are not shown here.
            </Text>
            <Anchor component={Link} to="/auth/account/sessions" size="sm">
              Review sessions and devices
            </Anchor>
          </Stack>
        </Paper>

        <Paper
          withBorder
          p="md"
          component="section"
          aria-labelledby="automation-heading"
        >
          <Stack gap="xs">
            <Title order={3} size="h4" id="automation-heading">
              Automation
            </Title>
            <Text size="sm">
              Scoped credentials for scripts expire and can be revoked. They are not
              interactive sessions.
            </Text>
            <Anchor component={Link} to="/auth/account/automation" size="sm">
              Manage automation credentials
            </Anchor>
          </Stack>
        </Paper>

        <Paper
          withBorder
          p="md"
          component="section"
          aria-labelledby="compatibility-heading"
        >
          <Stack gap="xs">
            <Title order={3} size="h4" id="compatibility-heading">
              Compatibility apps
            </Title>
            <Text size="sm">
              OpenSubsonic and Jellyfin credentials let a separate player connect as
              this account. They never create a browser session.
            </Text>
            <Anchor component={Link} to="/auth/account/compatibility" size="sm">
              Manage compatibility credentials
            </Anchor>
          </Stack>
        </Paper>
      </SimpleGrid>

      <Alert color="blue" role="note" icon={<ThemeIcon variant="light">i</ThemeIcon>}>
        Melodee support will never ask for a sign-in link, device code or automation
        token. If someone does, do not share it.
      </Alert>
    </Stack>
  );
}
