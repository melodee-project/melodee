import { useRef, useState } from "react";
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
  TextInput,
  Title,
} from "@mantine/core";
import { ApiError, isReauthenticationRequired } from "../api/client";
import {
  finishPasskeyRegistration,
  listPasskeys,
  revokePasskey,
  startPasskeyRegistration,
  updatePasskeyLabel,
} from "../api/passkeys";
import type { PasskeySummary } from "../api/passkeys";
import {
  isWebAuthnSupported,
  serializeRegistrationCredential,
  toCreationOptions,
} from "../features/passkeys/encoding";
import { passkeyErrorMessage } from "../features/passkeys/errors";
import { useCapabilities } from "../features/capabilities/useCapabilities";
import { useSessionResource } from "../features/session/useSessionResource";
import { useStepUp } from "../features/step-up/useStepUp";
import {
  EmptyState,
  ErrorState,
  LoadingState,
  SignInRequired,
} from "../components/feedback";

const CONTINUATION = "/auth/account/passkeys";

const TRANSPORT_LABELS: Readonly<Record<string, string>> = {
  internal: "This device",
  usb: "USB security key",
  nfc: "NFC security key",
  ble: "Bluetooth security key",
  hybrid: "Phone or tablet",
  "smart-card": "Smart card",
};

function transportText(transports: string | null | undefined): string {
  if (!transports) return "Transport not reported";
  const labels = transports
    .split(",")
    .map((transport) => transport.trim())
    .filter(Boolean)
    .map((transport) => TRANSPORT_LABELS[transport] ?? transport);
  return labels.length > 0 ? labels.join(", ") : "Transport not reported";
}

function timestamp(millis: number | null | undefined): string {
  if (millis === null || millis === undefined) return "Not recorded";
  const date = new Date(millis);
  return Number.isNaN(date.getTime()) ? "Not recorded" : date.toLocaleString();
}

function passkeyLabel(passkey: PasskeySummary): string {
  return passkey.label?.trim() || "Unlabelled passkey";
}

export function PasskeysPage() {
  const resource = useSessionResource((signal) => listPasskeys(signal));
  const { capabilities } = useCapabilities();
  const { promptStepUp } = useStepUp();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [cancelController, setCancelController] = useState<AbortController | null>(
    null,
  );
  const [labelTarget, setLabelTarget] = useState<PasskeySummary | null>(null);
  const [labelValue, setLabelValue] = useState("");
  const [revokeTarget, setRevokeTarget] = useState<PasskeySummary | null>(null);
  const operationRef = useRef(false);

  const passkeyCapability = capabilities?.auth.passkey;
  const webAuthn = isWebAuthnSupported();
  const enrollmentAvailable =
    passkeyCapability?.enabled === true &&
    passkeyCapability.protectedStorageWritable &&
    webAuthn;

  const addPasskey = async () => {
    if (operationRef.current) return;
    operationRef.current = true;
    setAdding(true);
    setError(null);
    setNotice(null);
    const controller = new AbortController();
    setCancelController(controller);
    try {
      if (!webAuthn) {
        setError(
          "This browser does not support WebAuthn passkeys. Use a current browser on a supported device.",
        );
        return;
      }
      const register = async () => {
        const challenge = await startPasskeyRegistration();
        const credential = await navigator.credentials.create({
          publicKey: toCreationOptions(challenge),
          signal: controller.signal,
        });
        const payload = serializeRegistrationCredential(credential);
        if (!payload) {
          throw new DOMException("cancelled", "AbortError");
        }
        return finishPasskeyRegistration(payload);
      };

      let result;
      try {
        result = await register();
      } catch (failure) {
        if (!isReauthenticationRequired(failure)) throw failure;
        const outcome = await promptStepUp(CONTINUATION);
        if (outcome !== "stepped_up") return;
        result = await register();
      }
      setNotice(
        `${result.backedUp ? "Passkey added. The authenticator reports it is backed up." : "Passkey added to this account."} Give it a recognisable label below so you can identify it later.`,
      );
      resource.reload();
    } catch (failure) {
      if (failure instanceof DOMException && failure.name === "AbortError") {
        setNotice("Passkey creation was cancelled. Nothing was added.");
      } else {
        setError(passkeyErrorMessage(failure));
      }
    } finally {
      setCancelController(null);
      operationRef.current = false;
      setAdding(false);
    }
  };

  const cancelAdd = () => {
    cancelController?.abort();
  };

  const saveLabel = async () => {
    if (!labelTarget || busy) return;
    const target = labelTarget;
    const next = labelValue.trim() === "" ? null : labelValue.trim();
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      try {
        await updatePasskeyLabel(target.id, next);
      } catch (failure) {
        if (!isReauthenticationRequired(failure)) throw failure;
        // Close this modal before the step-up dialog opens so the two Mantine
        // overlays cannot stack and intercept each other's controls.
        setLabelTarget(null);
        const outcome = await promptStepUp(CONTINUATION);
        if (outcome !== "stepped_up") return;
        await updatePasskeyLabel(target.id, next);
      }
      setLabelTarget(null);
      setNotice("Passkey label updated.");
      resource.reload();
    } catch (failure) {
      setError(passkeyErrorMessage(failure));
    } finally {
      setBusy(false);
    }
  };

  const removePasskey = async () => {
    if (!revokeTarget || busy) return;
    const target = revokeTarget;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      try {
        await revokePasskey(target.id);
      } catch (failure) {
        if (!isReauthenticationRequired(failure)) throw failure;
        setRevokeTarget(null);
        const outcome = await promptStepUp(CONTINUATION);
        if (outcome !== "stepped_up") return;
        await revokePasskey(target.id);
      }
      setRevokeTarget(null);
      setNotice("Passkey removed. Other registered methods remain available.");
      resource.reload();
    } catch (failure) {
      if (
        failure instanceof ApiError &&
        failure.status === 409 &&
        failure.code === "last_usable_path"
      ) {
        setError(
          "This is the last usable sign-in path. Add or verify another sign-in method before removing this passkey.",
        );
        setRevokeTarget(null);
      } else {
        setError(passkeyErrorMessage(failure));
        if (failure instanceof ApiError && failure.status === 404) {
          setRevokeTarget(null);
          resource.reload();
        }
      }
    } finally {
      setBusy(false);
    }
  };

  if (resource.status === "loading") return <LoadingState label="Loading passkeys…" />;
  if (resource.status === "needsSignIn") {
    return <SignInRequired continuation={CONTINUATION} />;
  }
  if (resource.status === "error" || !resource.data) {
    return (
      <ErrorState
        message="Your passkeys could not be loaded."
        onRetry={resource.reload}
      />
    );
  }

  const passkeys = resource.data;

  return (
    <Stack gap="lg">
      <div>
        <Title order={2}>Passkeys</Title>
        <Text c="dimmed" mt={4}>
          A passkey lets this device sign in with its screen lock, fingerprint, face or
          PIN. Melodee receives only the public credential and never your biometric
          data.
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

      {passkeyCapability?.enabled === false && (
        <Alert color="yellow" role="alert">
          Passkeys are not enabled on this Melodee server. The operator must configure
          WebAuthn for this origin.
        </Alert>
      )}

      {passkeyCapability?.enabled && !passkeyCapability.protectedStorageWritable && (
        <Alert color="yellow" role="alert">
          Passkey sign-in data cannot be stored because this server has no writable
          protected storage volume. Existing passkeys may still sign in, but new
          enrollment returns an error until the operator registers a writable volume.
        </Alert>
      )}

      {passkeys.length === 0 ? (
        <EmptyState title="No passkeys registered">
          Add a passkey from this device or a security key. Keep another sign-in method
          available as a backup.
        </EmptyState>
      ) : (
        <Paper withBorder p="md" component="section" aria-labelledby="passkey-list">
          <Stack gap="sm">
            <Title order={3} size="h4" id="passkey-list">
              Registered passkeys
            </Title>
            <Table striped>
              <Table.Thead>
                <Table.Tr>
                  <Table.Th>Label</Table.Th>
                  <Table.Th>Created</Table.Th>
                  <Table.Th>Last used</Table.Th>
                  <Table.Th>Storage</Table.Th>
                  <Table.Th>Actions</Table.Th>
                </Table.Tr>
              </Table.Thead>
              <Table.Tbody>
                {passkeys.map((passkey) => (
                  <Table.Tr key={passkey.id}>
                    <Table.Td>
                      <Text size="sm" fw={500}>
                        {passkeyLabel(passkey)}
                      </Text>
                      <Text size="xs" c="dimmed">
                        {transportText(passkey.transports)}
                      </Text>
                    </Table.Td>
                    <Table.Td>
                      <Text size="xs">{timestamp(passkey.createdAtMillis)}</Text>
                    </Table.Td>
                    <Table.Td>
                      <Text size="xs">{timestamp(passkey.lastUsedAtMillis)}</Text>
                    </Table.Td>
                    <Table.Td>
                      <Badge variant="light" color={passkey.backedUp ? "teal" : "gray"}>
                        {passkey.backedUp ? "Backed up" : "This device"}
                      </Badge>
                    </Table.Td>
                    <Table.Td>
                      <Group gap="xs">
                        <Button
                          size="compact-xs"
                          variant="subtle"
                          onClick={() => {
                            setLabelTarget(passkey);
                            setLabelValue(passkey.label ?? "");
                          }}
                        >
                          Edit label
                        </Button>
                        <Button
                          size="compact-xs"
                          variant="light"
                          color="red"
                          onClick={() => setRevokeTarget(passkey)}
                        >
                          Remove
                        </Button>
                      </Group>
                    </Table.Td>
                  </Table.Tr>
                ))}
              </Table.Tbody>
            </Table>
          </Stack>
        </Paper>
      )}

      <Paper withBorder p="md" component="section" aria-labelledby="add-passkey">
        <Stack gap="sm">
          <Title order={3} size="h4" id="add-passkey">
            Add a passkey
          </Title>
          <Text size="sm">
            You will be asked to approve the passkey with this device or a security key.
            The server issues a one-time ceremony; nothing is registered until the
            authenticator completes it.
          </Text>
          {!webAuthn && (
            <Alert color="gray" role="status">
              This browser does not expose the WebAuthn APIs needed for passkeys.
            </Alert>
          )}
          <Group>
            <Button
              onClick={() => void addPasskey()}
              loading={adding}
              disabled={!enrollmentAvailable}
            >
              Add a passkey
            </Button>
            {adding && (
              <Button variant="subtle" onClick={cancelAdd}>
                Cancel
              </Button>
            )}
          </Group>
          {passkeyCapability?.enabled &&
            !passkeyCapability.protectedStorageWritable && (
              <Text size="xs" c="dimmed">
                Enrollment is unavailable until the operator provides writable protected
                storage.
              </Text>
            )}
          {passkeyCapability?.enabled && passkeyCapability.origin && (
            <Text size="xs" c="dimmed">
              Passkeys are bound to this origin: {window.location.origin}. Open Melodee
              at that exact address to enroll or use a passkey.
            </Text>
          )}
        </Stack>
      </Paper>

      <Modal
        opened={labelTarget !== null}
        onClose={() => setLabelTarget(null)}
        title="Edit passkey label"
        centered
      >
        <Stack gap="md">
          <TextInput
            label="Label"
            description="For example: Work laptop, YubiKey, Phone. Leave blank to remove the label."
            value={labelValue}
            maxLength={100}
            onChange={(event) => setLabelValue(event.currentTarget.value)}
          />
          <Group justify="flex-end">
            <Button
              variant="subtle"
              onClick={() => setLabelTarget(null)}
              disabled={busy}
            >
              Cancel
            </Button>
            <Button onClick={() => void saveLabel()} loading={busy}>
              Save label
            </Button>
          </Group>
        </Stack>
      </Modal>

      <Modal
        opened={revokeTarget !== null}
        onClose={() => setRevokeTarget(null)}
        title="Remove this passkey?"
        centered
      >
        <Stack gap="md">
          <Text size="sm">
            {revokeTarget ? `"${passkeyLabel(revokeTarget)}"` : "This passkey"} will no
            longer sign in. Other methods remain unless the server refuses because this
            is your last usable sign-in path.
          </Text>
          <Group justify="flex-end">
            <Button
              variant="subtle"
              onClick={() => setRevokeTarget(null)}
              disabled={busy}
            >
              Cancel
            </Button>
            <Button color="red" onClick={() => void removePasskey()} loading={busy}>
              Remove passkey
            </Button>
          </Group>
        </Stack>
      </Modal>
    </Stack>
  );
}
