import { useEffect, useState } from "react";
import type { FormEvent } from "react";
import {
  Alert,
  Anchor,
  Button,
  Group,
  List,
  Paper,
  Stack,
  Text,
  TextInput,
  Title,
} from "@mantine/core";
import { Link, useNavigate, useSearchParams } from "react-router";
import { ApiError } from "../api/client";
import { completeBootstrap } from "../api/auth";
import {
  clearContinuation,
  consumeContinuation,
  isAdminContinuation,
  rememberContinuation,
  safeContinuation,
} from "../api/continuation";
import { bootstrapMessage } from "../features/auth/messages";
import { describeSignInReadiness } from "../features/account/readiness";
import { useCapabilities } from "../features/capabilities/useCapabilities";
import { useSession } from "../features/session/useSession";
import { ErrorState, LoadingState } from "../components/feedback";

const CHALLENGE = /^[0-9a-fA-F]{64}$/;

export function BootstrapPage() {
  const navigate = useNavigate();
  const [params] = useSearchParams();
  const continuation = params.get("continue");
  const { markAuthenticated } = useSession();
  const { status, capabilities, error: capabilitiesError, reload } = useCapabilities();
  const [code, setCode] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [validation, setValidation] = useState<string | null>(null);
  const [alreadyComplete, setAlreadyComplete] = useState(false);

  useEffect(() => {
    if (safeContinuation(continuation)) rememberContinuation(continuation);
    else clearContinuation();
  }, [continuation]);

  const submit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (busy) return;
    const trimmed = code.trim();
    if (!CHALLENGE.test(trimmed)) {
      setValidation(
        "Enter the exact 64-character hexadecimal challenge printed by the local bootstrap command.",
      );
      return;
    }
    setValidation(null);
    setBusy(true);
    setError(null);
    try {
      const session = await completeBootstrap(trimmed);
      markAuthenticated(session);
      setCode("");
      const target = consumeContinuation();
      if (isAdminContinuation(target)) {
        window.location.assign(target);
        return;
      }
      navigate(target === "/auth/account" ? "/auth/account?bootstrap=1" : target, {
        replace: true,
      });
    } catch (failure) {
      if (failure instanceof ApiError && failure.status === 409) {
        // The challenge was consumed before this page could use it. Reopening or
        // replaying must show the reviewed completion state, never a success.
        setCode("");
        setAlreadyComplete(true);
        return;
      }
      setError(
        failure instanceof ApiError
          ? bootstrapMessage(failure)
          : "Bootstrap could not be completed. Check the server operator guidance.",
      );
    } finally {
      setBusy(false);
    }
  };

  if (status === "loading")
    return <LoadingState label="Checking installation state…" />;
  if (status === "error") {
    return (
      <ErrorState
        title="Bootstrap is not available"
        message="The account service could not be reached. Check the server and try again."
        onRetry={reload}
      />
    );
  }
  if (!capabilities) return null;

  const bootstrapState = capabilities.auth.bootstrap;

  if (alreadyComplete || bootstrapState === "complete") {
    return <BootstrapComplete />;
  }

  const readiness = describeSignInReadiness({
    verifiedContacts: 0,
    passkeys: 0,
    identities: 0,
    emailEnabled: capabilities.auth.magicLink.enabled,
    recoveryEnabled: capabilities.auth.recovery.enabled,
    passkeyEnabled: capabilities.auth.passkey.enabled,
    passkeyStorageWritable: capabilities.auth.passkey.protectedStorageWritable,
    googleBrowserEnabled:
      capabilities.auth.google.enabled === true &&
      Boolean(capabilities.auth.google.browserReturnUrl),
  });
  const prerequisites = [
    readiness.mailPrerequisite,
    readiness.passkeyPrerequisite,
  ].filter((step): step is string => step !== null);

  if (bootstrapState === "uninitialized" || bootstrapState === "unknown") {
    return (
      <Stack gap="md">
        <Title order={2}>Installation setup</Title>
        <Alert color="yellow" role="alert">
          The installation is not ready for setup yet. The server operator must run
          <code> python3 scripts/system.py bootstrap --name "Administrator" </code>
          on the Melodee host to create the first administrator and issue a one-time
          challenge.
        </Alert>
        <List size="sm" spacing={6}>
          <List.Item>
            This page never creates an account or opens public registration.
          </List.Item>
          <List.Item>
            The bootstrap command must be run locally by someone with database access.
          </List.Item>
        </List>
        <Anchor component={Link} to="/auth/login">
          Return to sign in
        </Anchor>
      </Stack>
    );
  }

  return (
    <Stack gap="md">
      <div>
        <Title order={2}>Set up this Melodee installation</Title>
        <Text c="dimmed" mt={4}>
          This installation is waiting for its first administrator. Enter the one-time
          challenge printed by the server operator&apos;s local installation setup
          command.
        </Text>
      </div>

      <Alert color="yellow" role="alert">
        The challenge is a one-time secret. It is kept only in this page&apos;s memory,
        is never added to the URL or browser storage, and stops working after one
        successful use.
      </Alert>

      <Paper withBorder p="md" component="section" aria-labelledby="bootstrap-durable">
        <Stack gap="sm">
          <Title order={3} size="h4" id="bootstrap-durable">
            Before you sign out
          </Title>
          <Text size="sm">
            Bootstrap creates one ordinary administrator session in this browser. That
            session is not a durable sign-in method: before it ends, add and prove a
            method you can use to return.
          </Text>
          {prerequisites.length > 0 && (
            <List size="sm" spacing={6}>
              {prerequisites.map((step) => (
                <List.Item key={step}>{step}</List.Item>
              ))}
            </List>
          )}
          <Text size="sm">
            <Text span fw={600}>
              Account recovery:
            </Text>{" "}
            {readiness.recoveryStatus}{" "}
            {!capabilities.auth.recovery.enabled &&
              "Ask the operator to configure email delivery; there is no universal bypass when every method is lost."}
          </Text>
          <Text size="xs" c="dimmed">
            After the challenge is consumed, this page can only show the completion
            state. It never replays the challenge or issues another session.
          </Text>
        </Stack>
      </Paper>

      {error && (
        <Alert color="red" role="alert">
          {error}
        </Alert>
      )}

      <form onSubmit={submit} noValidate>
        <Stack gap="sm">
          <TextInput
            label="Bootstrap challenge"
            description="64 hexadecimal characters."
            name="bootstrap-challenge"
            autoComplete="off"
            spellCheck={false}
            styles={{ input: { fontFamily: "monospace" } }}
            value={code}
            error={validation}
            onChange={(event) => setCode(event.currentTarget.value)}
            required
          />
          <Button type="submit" loading={busy}>
            Complete bootstrap
          </Button>
        </Stack>
      </form>

      <List size="sm" spacing={6}>
        <List.Item>
          This creates one ordinary administrator session. It does not create a
          permanent privileged endpoint or a default password.
        </List.Item>
        <List.Item>
          Immediately add a verified contact or passkey before signing out.
        </List.Item>
        <List.Item>
          If the installation is already complete, the server returns a conflict and
          this page will not claim success.
        </List.Item>
      </List>

      {capabilitiesError && (
        <Text size="xs" c="dimmed">
          Capability information is incomplete; the server still validates the
          challenge.
        </Text>
      )}

      <Anchor component={Link} to="/auth/login">
        Return to sign in
      </Anchor>
    </Stack>
  );
}

function BootstrapComplete() {
  return (
    <Stack gap="md">
      <Title order={2}>Installation setup</Title>
      <Alert color="teal" role="status">
        <Text fw={600}>This Melodee installation is already set up.</Text>
        <Text size="sm">
          The one-time setup challenge has been consumed and cannot be replayed.
          Reopening this page never creates another administrator session.
        </Text>
      </Alert>
      <Text size="sm">
        Sign in with the durable method you established, then review whether account
        recovery is ready. If you are already signed in, open your account to check.
      </Text>
      <Group>
        <Button component={Link} to="/auth/login">
          Go to sign in
        </Button>
        <Anchor component={Link} to="/auth/account">
          Review sign-in readiness
        </Anchor>
      </Group>
    </Stack>
  );
}
