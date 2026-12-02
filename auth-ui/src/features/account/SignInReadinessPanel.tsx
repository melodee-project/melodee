import {
  Alert,
  Badge,
  Button,
  Group,
  List,
  Paper,
  Stack,
  Text,
  Title,
} from "@mantine/core";
import { Link } from "react-router";
import { useCapabilities } from "../capabilities/useCapabilities";
import { describeSignInReadiness } from "./readiness";
import type { SignInReadiness, SignInReadinessPhase } from "./readiness";

const PHASE_META: Readonly<
  Record<
    SignInReadinessPhase,
    { badge: string; color: "yellow" | "orange" | "teal"; title: string }
  >
> = {
  bootstrap_in_progress: {
    badge: "Setup in progress",
    color: "yellow",
    title: "Add a durable sign-in method before signing out",
  },
  durable_no_recovery: {
    badge: "Recovery not ready",
    color: "orange",
    title: "A durable sign-in method exists, but recovery does not",
  },
  recoverable: {
    badge: "Recovery ready",
    color: "teal",
    title: "Sign-in and recovery are ready",
  },
};

function phaseBody(readiness: SignInReadiness): string {
  if (readiness.phase === "bootstrap_in_progress") {
    return "Bootstrap gave this browser one administrator session, but this account has no durable sign-in method yet. If this session ends before you add and prove one, you cannot sign in again.";
  }
  if (readiness.phase === "durable_no_recovery") {
    return readiness.passkeyOnly
      ? "Only passkeys are registered and no verified email address is enrolled. If you lose every passkey, this account has no supported recovery alternative."
      : "You can sign in again with a durable method, but there is no verified email recovery path. If you lose access to that method, this account cannot be recovered through the supported flow.";
  }
  return "This account can sign in again with a durable method and can be recovered through a verified contact. Keep a backup authenticator where possible and keep your email address current.";
}

export function SignInReadinessPanel({
  verifiedContacts,
  passkeys,
  identities,
}: {
  verifiedContacts: number;
  passkeys: number;
  identities: number;
}) {
  const { capabilities } = useCapabilities();
  if (!capabilities) return null;

  const auth = capabilities.auth;
  const readiness = describeSignInReadiness({
    verifiedContacts,
    passkeys,
    identities,
    emailEnabled: auth.magicLink.enabled,
    recoveryEnabled: auth.recovery.enabled,
    passkeyEnabled: auth.passkey.enabled,
    passkeyStorageWritable: auth.passkey.protectedStorageWritable,
    googleBrowserEnabled:
      auth.google.enabled === true && Boolean(auth.google.browserReturnUrl),
  });
  const meta = PHASE_META[readiness.phase];

  const canAddEmail = auth.magicLink.enabled && verifiedContacts === 0;
  const canAddPasskey =
    auth.passkey.enabled && auth.passkey.protectedStorageWritable && passkeys === 0;
  const canLinkGoogle =
    auth.google.enabled === true &&
    Boolean(auth.google.browserReturnUrl) &&
    identities === 0;
  const nextSteps = [readiness.mailPrerequisite, readiness.passkeyPrerequisite].filter(
    (step): step is string => step !== null,
  );

  return (
    <Paper withBorder p="md" component="section" aria-labelledby="readiness-heading">
      <Stack gap="sm">
        <Group justify="space-between" align="center" wrap="wrap">
          <Title order={3} size="h4" id="readiness-heading">
            Sign-in readiness
          </Title>
          <Badge color={meta.color} variant="light">
            {meta.badge}
          </Badge>
        </Group>

        <Alert
          color={meta.color}
          role={readiness.phase === "recoverable" ? "status" : "alert"}
        >
          <Text fw={600}>{meta.title}</Text>
          <Text size="sm">{phaseBody(readiness)}</Text>
        </Alert>

        <List size="sm" spacing={4}>
          <List.Item>
            <Text span fw={600}>
              Email sign-in:
            </Text>{" "}
            {readiness.emailStatus}
          </List.Item>
          <List.Item>
            <Text span fw={600}>
              Passkeys:
            </Text>{" "}
            {readiness.passkeyStatus}
          </List.Item>
          <List.Item>
            <Text span fw={600}>
              Account recovery:
            </Text>{" "}
            {readiness.recoveryStatus}
          </List.Item>
        </List>

        {nextSteps.length > 0 && (
          <div>
            <Text size="sm" fw={600} mb={4}>
              {readiness.hasRecoveryPath ? "Optional hardening" : "What to do next"}
            </Text>
            <List size="sm" spacing={4}>
              {nextSteps.map((step) => (
                <List.Item key={step}>{step}</List.Item>
              ))}
            </List>
          </div>
        )}

        {(canAddEmail || canAddPasskey || canLinkGoogle) && (
          <Group gap="sm">
            {canAddEmail && (
              <Button
                component={Link}
                to="/auth/account/contacts"
                size="compact-sm"
                variant="light"
              >
                Add a verified email
              </Button>
            )}
            {canAddPasskey && (
              <Button
                component={Link}
                to="/auth/account/passkeys"
                size="compact-sm"
                variant="light"
              >
                Add a passkey
              </Button>
            )}
            {canLinkGoogle && (
              <Button
                component={Link}
                to="/auth/account/identities"
                size="compact-sm"
                variant="light"
              >
                Link a Google identity
              </Button>
            )}
          </Group>
        )}
      </Stack>
    </Paper>
  );
}
