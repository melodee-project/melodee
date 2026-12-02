import { useState } from "react";
import { Alert, Anchor, Button, List, Stack, Text, Title } from "@mantine/core";
import { Link, useNavigate } from "react-router";
import { ApiError } from "../api/client";
import { confirmRecovery } from "../api/auth";
import { takeOneTimeToken } from "../features/auth/one-time-token";
import { recoveryConfirmMessage } from "../features/auth/messages";
import { useSession } from "../features/session/useSession";

export function RecoveryConfirmPage() {
  const navigate = useNavigate();
  const { markAuthenticated } = useSession();
  const [token] = useState<string | null>(() => takeOneTimeToken("token"));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const confirm = async () => {
    if (!token || busy) return;
    setBusy(true);
    setError(null);
    try {
      const session = await confirmRecovery(token);
      markAuthenticated(session);
      navigate("/auth/account?recovered=1", { replace: true });
    } catch (failure) {
      setError(
        failure instanceof ApiError
          ? recoveryConfirmMessage(failure)
          : "Account recovery could not be completed. Request a new link.",
      );
    } finally {
      setBusy(false);
    }
  };

  return (
    <Stack gap="md">
      <div>
        <Title order={2}>Confirm account recovery</Title>
        <Text c="dimmed" mt={4}>
          Confirm only if you requested this recovery and it is for the account you
          expect.
        </Text>
      </div>

      {token === null ? (
        <Alert color="yellow" role="alert">
          This recovery link is missing its token, or the page was reloaded after the
          token was cleared. Request a new recovery link.
        </Alert>
      ) : (
        <Alert color="yellow" role="alert">
          Confirming signs out every other Melodee session for this account, including
          devices you may not recognise. The recovery link is single-use.
        </Alert>
      )}

      {error && (
        <Alert color="red" role="alert">
          {error}
        </Alert>
      )}

      <List size="sm" spacing={6}>
        <List.Item>Your account, contacts and passkeys are not replaced.</List.Item>
        <List.Item>
          Existing sessions are revoked; this browser receives a fresh session.
        </List.Item>
        <List.Item>
          After recovering, add a passkey or verify a contact so you are not dependent
          on this link again.
        </List.Item>
      </List>

      <Stack gap="sm">
        <Button onClick={() => void confirm()} disabled={token === null} loading={busy}>
          Recover my account
        </Button>
        <Text size="sm" c="dimmed">
          Did not request this?{" "}
          <Anchor component={Link} to="/auth/login">
            Return to sign in
          </Anchor>{" "}
          without confirming. If you are concerned, contact the server operator.
        </Text>
      </Stack>
    </Stack>
  );
}
