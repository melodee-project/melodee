import { useEffect, useState } from "react";
import type { FormEvent } from "react";
import {
  Alert,
  Anchor,
  Button,
  List,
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

  const state = capabilities.auth.bootstrap;

  if (state === "complete") {
    return (
      <Stack gap="md">
        <Title order={2}>Installation setup</Title>
        <Alert color="teal" role="status">
          This Melodee installation is already set up. The one-time setup challenge can
          no longer be used.
        </Alert>
        <Anchor component={Link} to="/auth/login">
          Go to sign in
        </Anchor>
      </Stack>
    );
  }

  if (state === "uninitialized" || state === "unknown") {
    return (
      <Stack gap="md">
        <Title order={2}>Installation setup</Title>
        <Alert color="yellow" role="alert">
          The installation is not ready for setup yet. The server operator must run the
          local Melodee installation setup command to create the first administrator and
          issue a one-time challenge.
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
