import { useState } from "react";
import {
  Alert,
  Badge,
  Button,
  Group,
  Modal,
  Paper,
  Stack,
  Table,
  Text,
  Title,
} from "@mantine/core";
import { ApiError } from "../api/client";
import {
  listSessions,
  revokeOtherSessionFamilies,
  revokeSession,
} from "../api/account";
import type { AccountSession } from "../api/account";
import { accountErrorMessage } from "../features/auth/messages";
import { useSessionResource } from "../features/session/useSessionResource";
import {
  EmptyState,
  ErrorState,
  LoadingState,
  SignInRequired,
} from "../components/feedback";

const CONTINUATION = "/auth/account/sessions";

function when(millis: number): string {
  const date = new Date(millis);
  return Number.isNaN(date.getTime()) ? "Unknown" : date.toLocaleString();
}

export function SessionsPage() {
  const resource = useSessionResource((signal) => listSessions(signal));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [confirmOne, setConfirmOne] = useState<AccountSession | null>(null);
  const [confirmOthers, setConfirmOthers] = useState(false);

  const revokeOne = async () => {
    if (!confirmOne || busy) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await revokeSession(confirmOne.id);
      setConfirmOne(null);
      setNotice("Session revoked. Any device using it must sign in again.");
      resource.reload();
    } catch (failure) {
      setError(
        failure instanceof ApiError
          ? accountErrorMessage(failure)
          : "The session could not be revoked. Try again.",
      );
    } finally {
      setBusy(false);
    }
  };

  const revokeOthers = async () => {
    if (busy) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const revoked = await revokeOtherSessionFamilies();
      setConfirmOthers(false);
      setNotice(
        revoked > 0
          ? `${revoked} other ${revoked === 1 ? "session" : "sessions"} revoked. This browser remains signed in.`
          : "No other active sessions were found. This browser remains signed in.",
      );
      resource.reload();
    } catch (failure) {
      setError(
        failure instanceof ApiError
          ? accountErrorMessage(failure)
          : "Other sessions could not be revoked. Try again.",
      );
    } finally {
      setBusy(false);
    }
  };

  if (resource.status === "loading") return <LoadingState label="Loading sessions…" />;
  if (resource.status === "needsSignIn") {
    return <SignInRequired continuation={CONTINUATION} />;
  }
  if (resource.status === "error" || !resource.data) {
    return (
      <ErrorState
        message="Your sessions could not be loaded."
        onRetry={resource.reload}
      />
    );
  }

  const sessions = resource.data;
  const others = sessions.filter((session) => !session.current);

  return (
    <Stack gap="lg">
      <div>
        <Title order={2}>Sessions</Title>
        <Text c="dimmed" mt={4}>
          These are interactive sign-ins for this account. A session can be revoked
          immediately; the device using it must sign in again.
        </Text>
      </div>

      {notice && (
        <Alert color="teal" role="status">
          {notice}
        </Alert>
      )}
      {error && (
        <Alert color="red" role="alert">
          {error}
        </Alert>
      )}

      {sessions.length === 0 ? (
        <EmptyState title="No sessions reported">
          The server did not return an active session for this browser. Sign in again to
          manage sessions.
        </EmptyState>
      ) : (
        <Paper withBorder p="md" component="section" aria-labelledby="session-list">
          <Stack gap="sm">
            <Title order={3} size="h4" id="session-list">
              Active sessions
            </Title>
            <Table striped>
              <Table.Thead>
                <Table.Tr>
                  <Table.Th>Method</Table.Th>
                  <Table.Th>Signed in</Table.Th>
                  <Table.Th>Rotates</Table.Th>
                  <Table.Th>Expires</Table.Th>
                  <Table.Th>Action</Table.Th>
                </Table.Tr>
              </Table.Thead>
              <Table.Tbody>
                {sessions.map((session) => (
                  <Table.Tr key={session.id}>
                    <Table.Td>
                      <Group gap="xs">
                        <Text size="sm">{session.method}</Text>
                        {session.current && (
                          <Badge color="teal" variant="light">
                            This browser
                          </Badge>
                        )}
                      </Group>
                    </Table.Td>
                    <Table.Td>
                      <Text size="xs">{when(session.issuedAtMillis)}</Text>
                    </Table.Td>
                    <Table.Td>
                      <Text size="xs">{when(session.rotateAtMillis)}</Text>
                    </Table.Td>
                    <Table.Td>
                      <Text size="xs">{when(session.absoluteExpiryMillis)}</Text>
                    </Table.Td>
                    <Table.Td>
                      {session.current ? (
                        <Text size="xs" c="dimmed">
                          Use Sign out
                        </Text>
                      ) : (
                        <Button
                          size="compact-xs"
                          variant="light"
                          color="red"
                          disabled={busy}
                          onClick={() => setConfirmOne(session)}
                        >
                          Revoke
                        </Button>
                      )}
                    </Table.Td>
                  </Table.Tr>
                ))}
              </Table.Tbody>
            </Table>
          </Stack>
        </Paper>
      )}

      <Paper withBorder p="md" component="section" aria-labelledby="revoke-others">
        <Stack gap="sm">
          <Title order={3} size="h4" id="revoke-others">
            Sign out other sessions
          </Title>
          <Text size="sm">
            Revoke every other browser or native session for this account while keeping
            this browser signed in. Use this after losing a device.
          </Text>
          <Group>
            <Button
              variant="light"
              color="red"
              disabled={busy || others.length === 0}
              onClick={() => setConfirmOthers(true)}
            >
              Sign out other sessions
            </Button>
          </Group>
          {others.length === 0 && (
            <Text size="xs" c="dimmed">
              No other active sessions are reported.
            </Text>
          )}
        </Stack>
      </Paper>

      <Modal
        opened={confirmOne !== null}
        onClose={() => setConfirmOne(null)}
        title="Revoke this session?"
        centered
      >
        <Stack gap="md">
          <Text size="sm">
            The device using this session will be signed out immediately. This action
            cannot be undone.
          </Text>
          <Group justify="flex-end">
            <Button
              variant="subtle"
              onClick={() => setConfirmOne(null)}
              disabled={busy}
            >
              Cancel
            </Button>
            <Button color="red" onClick={() => void revokeOne()} loading={busy}>
              Revoke session
            </Button>
          </Group>
        </Stack>
      </Modal>

      <Modal
        opened={confirmOthers}
        onClose={() => setConfirmOthers(false)}
        title="Sign out other sessions?"
        centered
      >
        <Stack gap="md">
          <Text size="sm">
            Every other session for this account will be revoked. This browser stays
            signed in.
          </Text>
          <Group justify="flex-end">
            <Button
              variant="subtle"
              onClick={() => setConfirmOthers(false)}
              disabled={busy}
            >
              Cancel
            </Button>
            <Button color="red" onClick={() => void revokeOthers()} loading={busy}>
              Sign out other sessions
            </Button>
          </Group>
        </Stack>
      </Modal>
    </Stack>
  );
}
