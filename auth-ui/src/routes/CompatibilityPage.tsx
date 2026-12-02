import { useState } from "react";
import type { FormEvent } from "react";
import {
  Alert,
  Badge,
  Button,
  Group,
  Modal,
  Paper,
  SegmentedControl,
  Select,
  Stack,
  Table,
  Text,
  TextInput,
  Title,
} from "@mantine/core";
import { ApiError } from "../api/client";
import {
  createCompatibilityCredential,
  listCompatibilityCredentials,
  revokeCompatibilityCredential,
} from "../api/account";
import type {
  CompatibilityCredential,
  CompatibilityCredentialCreated,
  CompatibilityProtocol,
} from "../api/account";
import { accountErrorMessage } from "../features/auth/messages";
import { useSessionResource } from "../features/session/useSessionResource";
import {
  EmptyState,
  ErrorState,
  LoadingState,
  SignInRequired,
} from "../components/feedback";

const CONTINUATION = "/auth/account/compatibility";

const PROTOCOL_LABEL: Record<string, string> = {
  subsonic: "OpenSubsonic",
  jellyfin: "Jellyfin",
};

function timestamp(millis: number | null | undefined): string {
  if (millis === null || millis === undefined) return "Never";
  const date = new Date(millis);
  return Number.isNaN(date.getTime()) ? "Unknown" : date.toLocaleString();
}

type Filter = "all" | CompatibilityProtocol;

export function CompatibilityPage() {
  const [filter, setFilter] = useState<Filter>("all");
  const resource = useSessionResource((signal) =>
    listCompatibilityCredentials(filter === "all" ? null : filter, signal),
  );
  const [protocol, setProtocol] = useState<CompatibilityProtocol>("subsonic");
  const [label, setLabel] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [created, setCreated] = useState<CompatibilityCredentialCreated | null>(null);
  const [copied, setCopied] = useState<"secret" | "both" | null>(null);
  const [revokeTarget, setRevokeTarget] = useState<CompatibilityCredential | null>(
    null,
  );

  const create = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (busy) return;
    setError(null);
    setNotice(null);
    const trimmed = label.trim();
    if (trimmed === "") {
      setError("Give the credential a label so you can identify the device later.");
      return;
    }
    setBusy(true);
    try {
      const credential = await createCompatibilityCredential(protocol, trimmed);
      setCreated(credential);
      setCopied(null);
      setLabel("");
      resource.reload();
    } catch (failure) {
      if (
        failure instanceof ApiError &&
        failure.status === 422 &&
        failure.code === "invalid_credential"
      ) {
        setError(
          "The protocol or label was rejected by the server. Check them and try again.",
        );
      } else {
        setError(
          failure instanceof ApiError
            ? accountErrorMessage(failure)
            : "The compatibility credential could not be created. Try again.",
        );
      }
    } finally {
      setBusy(false);
    }
  };

  const copy = async (mode: "secret" | "both") => {
    if (!created) return;
    const value =
      mode === "both"
        ? `Username: ${created.username}\nPassword: ${created.secret}`
        : created.secret;
    try {
      await navigator.clipboard.writeText(value);
      setCopied(mode);
      setError(null);
    } catch {
      setError(
        "Clipboard access was blocked. Select the value and copy it manually before closing this dialog.",
      );
    }
  };

  const closeReveal = () => {
    setCreated(null);
    setCopied(null);
  };

  const revoke = async () => {
    if (!revokeTarget || busy) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await revokeCompatibilityCredential(revokeTarget.id);
      setNotice(
        "Compatibility credential revoked. The player using it will be denied.",
      );
      setRevokeTarget(null);
      resource.reload();
    } catch (failure) {
      setError(
        failure instanceof ApiError
          ? accountErrorMessage(failure)
          : "The credential could not be revoked. Try again.",
      );
    } finally {
      setBusy(false);
    }
  };

  return (
    <Stack gap="lg">
      <div>
        <Title order={2}>Compatibility apps</Title>
        <Text c="dimmed" mt={4}>
          Per-device credentials for OpenSubsonic and Jellyfin players. They
          authenticate a player as this account and are not interactive browser
          sessions.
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

      <Paper withBorder p="md" component="section" aria-labelledby="compat-list">
        <Stack gap="sm">
          <Group justify="space-between" align="center" wrap="wrap">
            <Title order={3} size="h4" id="compat-list">
              Credentials
            </Title>
            <SegmentedControl
              size="xs"
              value={filter}
              onChange={(value) => {
                setFilter(value as Filter);
                resource.reload();
              }}
              data={[
                { value: "all", label: "All" },
                { value: "subsonic", label: "OpenSubsonic" },
                { value: "jellyfin", label: "Jellyfin" },
              ]}
              aria-label="Filter by protocol"
            />
          </Group>

          {resource.status === "loading" && (
            <LoadingState label="Loading compatibility credentials…" />
          )}
          {resource.status === "needsSignIn" && (
            <SignInRequired continuation={CONTINUATION} />
          )}
          {resource.status === "error" && (
            <ErrorState
              message="Compatibility credentials could not be loaded."
              onRetry={resource.reload}
            />
          )}
          {resource.status === "ready" && resource.data?.length === 0 && (
            <EmptyState title="No compatibility credentials">
              Create one for each player or device that needs OpenSubsonic or Jellyfin
              access. Revoke a credential when you stop using that device.
            </EmptyState>
          )}
          {resource.status === "ready" && resource.data && resource.data.length > 0 && (
            <Table striped>
              <Table.Thead>
                <Table.Tr>
                  <Table.Th>Label</Table.Th>
                  <Table.Th>Protocol</Table.Th>
                  <Table.Th>Created</Table.Th>
                  <Table.Th>Last used</Table.Th>
                  <Table.Th>Status</Table.Th>
                  <Table.Th>Action</Table.Th>
                </Table.Tr>
              </Table.Thead>
              <Table.Tbody>
                {resource.data.map((credential) => (
                  <Table.Tr key={credential.id}>
                    <Table.Td>
                      <Text size="sm">{credential.label}</Text>
                    </Table.Td>
                    <Table.Td>
                      <Badge variant="light">
                        {PROTOCOL_LABEL[credential.protocol] ?? credential.protocol}
                      </Badge>
                    </Table.Td>
                    <Table.Td>
                      <Text size="xs">{timestamp(credential.createdAtMillis)}</Text>
                    </Table.Td>
                    <Table.Td>
                      <Text size="xs">{timestamp(credential.lastUsedMillis)}</Text>
                    </Table.Td>
                    <Table.Td>
                      <Badge
                        variant="light"
                        color={credential.revoked ? "gray" : "teal"}
                      >
                        {credential.revoked ? "Revoked" : "Active"}
                      </Badge>
                    </Table.Td>
                    <Table.Td>
                      {!credential.revoked && (
                        <Button
                          size="compact-xs"
                          variant="light"
                          color="red"
                          disabled={busy}
                          onClick={() => setRevokeTarget(credential)}
                        >
                          Revoke
                        </Button>
                      )}
                    </Table.Td>
                  </Table.Tr>
                ))}
              </Table.Tbody>
            </Table>
          )}
        </Stack>
      </Paper>

      <Paper withBorder p="md" component="section" aria-labelledby="create-compat">
        <form onSubmit={create} noValidate>
          <Stack gap="sm">
            <Title order={3} size="h4" id="create-compat">
              Create a credential
            </Title>
            <Text size="sm">
              The secret is displayed once. Melodee stores only a SHA-256 digest and
              cannot show it again.
            </Text>
            <Select
              label="Protocol"
              data={[
                { value: "subsonic", label: "OpenSubsonic" },
                { value: "jellyfin", label: "Jellyfin" },
              ]}
              value={protocol}
              onChange={(value) =>
                setProtocol(value === "jellyfin" ? "jellyfin" : "subsonic")
              }
              allowDeselect={false}
            />
            <TextInput
              label="Device label"
              description="For example: Living room speaker, Phone, Desktop player."
              maxLength={100}
              required
              value={label}
              onChange={(event) => setLabel(event.currentTarget.value)}
            />
            <Group>
              <Button type="submit" loading={busy}>
                Create credential
              </Button>
            </Group>
          </Stack>
        </form>
      </Paper>

      <Modal
        opened={created !== null}
        onClose={closeReveal}
        title="Copy these credentials now"
        centered
        closeOnClickOutside={false}
      >
        <Stack gap="md">
          <Alert color="yellow" role="alert">
            This secret is shown only once and cannot be recovered. Enter these values
            in the player&apos;s OpenSubsonic or Jellyfin settings. They are not a
            Melodee browser session.
          </Alert>
          {created && (
            <Stack gap="xs">
              <TextInput
                label="Username"
                value={created.username}
                readOnly
                onFocus={(event) => event.currentTarget.select()}
              />
              <TextInput
                label="Password / secret"
                value={created.secret}
                readOnly
                styles={{ input: { fontFamily: "monospace" } }}
                onFocus={(event) => event.currentTarget.select()}
              />
              <Text size="xs" c="dimmed">
                Protocol: {PROTOCOL_LABEL[created.protocol] ?? created.protocol} ·
                Created {timestamp(created.createdAtMillis)}
              </Text>
            </Stack>
          )}
          {copied && (
            <Text size="sm" c="teal" role="status">
              {copied === "both"
                ? "Username and secret copied."
                : "Secret copied to the clipboard."}
            </Text>
          )}
          <Group justify="flex-end">
            <Button variant="light" onClick={() => void copy("secret")}>
              Copy secret
            </Button>
            <Button variant="light" onClick={() => void copy("both")}>
              Copy both
            </Button>
            <Button onClick={closeReveal}>Done</Button>
          </Group>
        </Stack>
      </Modal>

      <Modal
        opened={revokeTarget !== null}
        onClose={() => setRevokeTarget(null)}
        title="Revoke this compatibility credential?"
        centered
      >
        <Stack gap="md">
          <Text size="sm">
            The player using{" "}
            {revokeTarget ? `“${revokeTarget.label}”` : "this credential"} will be
            denied immediately. This cannot be undone.
          </Text>
          <Group justify="flex-end">
            <Button
              variant="subtle"
              onClick={() => setRevokeTarget(null)}
              disabled={busy}
            >
              Cancel
            </Button>
            <Button color="red" onClick={() => void revoke()} loading={busy}>
              Revoke credential
            </Button>
          </Group>
        </Stack>
      </Modal>
    </Stack>
  );
}
