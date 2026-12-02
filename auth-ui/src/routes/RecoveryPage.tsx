import { useState } from "react";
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
import { Link } from "react-router";
import { ApiError } from "../api/client";
import { requestRecovery } from "../api/auth";
import { recoveryRequestMessage } from "../features/auth/messages";
import { useCapabilities } from "../features/capabilities/useCapabilities";
import { ErrorState, LoadingState } from "../components/feedback";

export function RecoveryPage() {
  const { status, capabilities, error: capabilitiesError, reload } = useCapabilities();
  const [email, setEmail] = useState("");
  const [phase, setPhase] = useState<"idle" | "sending" | "sent">("idle");
  const [error, setError] = useState<string | null>(null);

  const submit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (phase === "sending") return;
    setPhase("sending");
    setError(null);
    try {
      await requestRecovery(email.trim());
      setPhase("sent");
    } catch (failure) {
      setPhase("idle");
      setError(
        failure instanceof ApiError
          ? recoveryRequestMessage(failure)
          : "Account recovery is temporarily unavailable. Try again later.",
      );
    }
  };

  if (status === "loading")
    return <LoadingState label="Checking recovery availability…" />;
  if (status === "error") {
    return (
      <ErrorState
        title="Recovery is not available"
        message="The account service could not be reached. Check the server and try again."
        onRetry={reload}
      />
    );
  }
  if (!capabilities) return null;

  if (!capabilities.auth.recovery.enabled) {
    return (
      <Stack gap="md">
        <Title order={2}>Recover your account</Title>
        <Alert color="yellow" role="alert">
          Email recovery is not enabled on this Melodee server. The operator must
          configure email delivery before recovery can be used.
        </Alert>
        <Text size="sm">
          <Anchor component={Link} to="/auth/login">
            Return to sign in
          </Anchor>
        </Text>
      </Stack>
    );
  }

  return (
    <Stack gap="md">
      <div>
        <Title order={2}>Recover your account</Title>
        <Text c="dimmed" mt={4}>
          Request a one-time recovery link for an email address verified on your Melodee
          account.
        </Text>
      </div>

      {phase === "sent" ? (
        <>
          <Alert color="teal" role="status">
            If that address can recover an account, a one-time recovery link has been
            sent. Open the link in this browser and confirm it explicitly.
          </Alert>
          <Stack gap="xs">
            <Text size="sm">
              Confirming recovery signs out every existing Melodee session for the
              account and creates a fresh session in this browser. You will then be able
              to add a new sign-in method.
            </Text>
            <Anchor component={Link} to="/auth/login">
              Return to sign in
            </Anchor>
          </Stack>
        </>
      ) : (
        <>
          {error && (
            <Alert color="red" role="alert">
              {error}
            </Alert>
          )}
          <form onSubmit={submit} noValidate>
            <Stack gap="sm">
              <TextInput
                label="Email address"
                description="Use an address already verified for the account you want to recover."
                type="email"
                name="email"
                autoComplete="email"
                inputMode="email"
                required
                value={email}
                onChange={(event) => setEmail(event.currentTarget.value)}
              />
              <Button type="submit" loading={phase === "sending"}>
                Send recovery link
              </Button>
            </Stack>
          </form>
          <List size="sm" spacing={6}>
            <List.Item>
              Recovery never reveals whether an email address is registered.
            </List.Item>
            <List.Item>
              A recovery link is single-use and expires quickly. Opening it does not
              recover the account until you confirm.
            </List.Item>
            <List.Item>
              If you still have an active session, prefer{" "}
              <Anchor component={Link} to="/auth/login">
                signing in normally
              </Anchor>{" "}
              and adding a backup method.
            </List.Item>
          </List>
          {capabilitiesError && (
            <Text size="xs" c="dimmed">
              Some capability information could not be loaded; the server remains the
              authority.
            </Text>
          )}
        </>
      )}
    </Stack>
  );
}
