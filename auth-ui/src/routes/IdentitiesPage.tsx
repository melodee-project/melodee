import { useEffect, useRef, useState } from "react";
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
import { ApiError, isReauthenticationRequired } from "../api/client";
import { createGoogleLinkNonce, linkGoogleIdentity } from "../api/auth";
import { listIdentities, unlinkIdentity } from "../api/account";
import type { Identity } from "../api/account";
import { accountErrorMessage } from "../features/auth/messages";
import {
  isGoogleLinkingConfigured,
  requestGoogleIdToken,
} from "../features/google/gis";
import { useCapabilities } from "../features/capabilities/useCapabilities";
import { useSessionResource } from "../features/session/useSessionResource";
import { useStepUp } from "../features/step-up/useStepUp";
import {
  EmptyState,
  ErrorState,
  LoadingState,
  SignInRequired,
} from "../components/feedback";

const CONTINUATION = "/auth/account/identities";

function googleLinkError(error: unknown): string {
  if (error instanceof ApiError) {
    if (error.status === 409 && error.code === "identity_conflict") {
      return "This Google identity is already linked to another Melodee account. Sign in to that account, unlink it there, or use a different Google account. Melodee never links accounts by email address.";
    }
    if (error.status === 401) {
      return "Google did not verify this identity. The one-time nonce may have expired; try again.";
    }
    if (error.status === 503) {
      return "Google verification is temporarily unavailable on this server. Try again later.";
    }
    if (error.code === "google_client_id_missing") {
      return "This Auth UI build has no Google client ID configured, so browser identity linking is unavailable.";
    }
    if (error.code === "google_script_unavailable") {
      return "The Google sign-in script could not be loaded. Check your connection and content-security policy, then try again.";
    }
    return accountErrorMessage(error);
  }
  if (typeof DOMException !== "undefined" && error instanceof DOMException) {
    if (error.name === "AbortError") {
      return "Google linking was cancelled. Nothing was linked.";
    }
  }
  return "Google linking did not complete. Nothing was linked.";
}

export function IdentitiesPage() {
  const resource = useSessionResource((signal) => listIdentities(signal));
  const { capabilities } = useCapabilities();
  const { promptStepUp } = useStepUp();
  const [identities, setIdentities] = useState<Identity[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<Identity | null>(null);
  const linkAbortRef = useRef<AbortController | null>(null);
  const linkingConfigured = isGoogleLinkingConfigured();

  useEffect(() => {
    if (resource.data) setIdentities(resource.data);
  }, [resource.data]);

  useEffect(
    () => () => {
      linkAbortRef.current?.abort();
    },
    [],
  );

  const startLink = async () => {
    if (busy) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    const controller = new AbortController();
    linkAbortRef.current = controller;
    try {
      let nonce;
      try {
        nonce = await createGoogleLinkNonce();
      } catch (failure) {
        if (!isReauthenticationRequired(failure)) throw failure;
        const outcome = await promptStepUp(CONTINUATION);
        if (outcome !== "stepped_up") return;
        nonce = await createGoogleLinkNonce();
      }
      const idToken = await requestGoogleIdToken(nonce.nonce, controller.signal);
      const linked = await linkGoogleIdentity(idToken);
      setNotice(
        `Linked ${linked.provider === "google" ? "Google" : linked.provider} identity. Unlinking later requires a recent sign-in.`,
      );
      resource.reload();
    } catch (failure) {
      if (failure instanceof DOMException && failure.name === "AbortError") {
        setNotice("Google linking was cancelled. Nothing was linked.");
      } else {
        setError(googleLinkError(failure));
      }
    } finally {
      linkAbortRef.current = null;
      setBusy(false);
    }
  };

  const unlink = async () => {
    if (!confirm || busy) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      try {
        await unlinkIdentity(confirm.id);
      } catch (failure) {
        if (!isReauthenticationRequired(failure)) throw failure;
        const outcome = await promptStepUp(CONTINUATION);
        if (outcome !== "stepped_up") return;
        await unlinkIdentity(confirm.id);
      }
      setNotice("Identity unlinked. Other sign-in methods remain available.");
      setConfirm(null);
      resource.reload();
    } catch (failure) {
      if (
        failure instanceof ApiError &&
        failure.status === 409 &&
        failure.code === "last_usable_path"
      ) {
        setError(
          "This is the last usable sign-in method. Add or verify another method before unlinking it.",
        );
      } else {
        setError(
          failure instanceof ApiError
            ? accountErrorMessage(failure)
            : "The identity could not be unlinked. Try again.",
        );
      }
    } finally {
      setBusy(false);
    }
  };

  if (resource.status === "loading") {
    return <LoadingState label="Loading linked identities…" />;
  }
  if (resource.status === "needsSignIn") {
    return <SignInRequired continuation={CONTINUATION} />;
  }
  if (resource.status === "error" || !resource.data) {
    return (
      <ErrorState
        message="Linked identities could not be loaded."
        onRetry={resource.reload}
      />
    );
  }

  const googleEnabled = capabilities?.auth.google.enabled === true;
  const list = identities ?? [];

  return (
    <Stack gap="lg">
      <div>
        <Title order={2}>Linked identities</Title>
        <Text c="dimmed" mt={4}>
          A linked provider signs in to this same Melodee account. An identity is never
          linked just because an email address matches.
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

      {list.length === 0 ? (
        <EmptyState title="No linked identities">
          You can sign in with a verified email address or a registered passkey without
          linking an external provider.
        </EmptyState>
      ) : (
        <Paper withBorder p="md" component="section" aria-labelledby="identity-list">
          <Stack gap="sm">
            <Title order={3} size="h4" id="identity-list">
              Providers
            </Title>
            <Table striped>
              <Table.Thead>
                <Table.Tr>
                  <Table.Th>Provider</Table.Th>
                  <Table.Th>Issuer</Table.Th>
                  <Table.Th>Linked</Table.Th>
                  <Table.Th>Action</Table.Th>
                </Table.Tr>
              </Table.Thead>
              <Table.Tbody>
                {list.map((identity) => (
                  <Table.Tr key={identity.id}>
                    <Table.Td>
                      <Badge variant="light">
                        {identity.provider === "google" ? "Google" : identity.provider}
                      </Badge>
                    </Table.Td>
                    <Table.Td>
                      <Text size="xs" style={{ overflowWrap: "anywhere" }}>
                        {identity.issuer}
                      </Text>
                    </Table.Td>
                    <Table.Td>
                      <Text size="sm">
                        {new Date(identity.linkedAtMillis).toLocaleString()}
                      </Text>
                    </Table.Td>
                    <Table.Td>
                      <Button
                        size="compact-xs"
                        variant="light"
                        color="red"
                        disabled={busy}
                        onClick={() => setConfirm(identity)}
                      >
                        Unlink
                      </Button>
                    </Table.Td>
                  </Table.Tr>
                ))}
              </Table.Tbody>
            </Table>
          </Stack>
        </Paper>
      )}

      <Paper withBorder p="md" component="section" aria-labelledby="link-google">
        <Stack gap="sm">
          <Title order={3} size="h4" id="link-google">
            Link Google
          </Title>
          {!googleEnabled && (
            <Alert color="gray" role="status">
              Google is not enabled on this Melodee server.
            </Alert>
          )}
          {googleEnabled && !linkingConfigured && (
            <Alert color="yellow" role="alert">
              Google is enabled on the server, but this Auth UI build has no public
              Google client ID configured. The operator must build the UI with the same
              Google client ID as the API before browser identity linking is available.
            </Alert>
          )}
          {googleEnabled && linkingConfigured && (
            <>
              <Text size="sm">
                Linking opens Google&apos;s consent prompt. The server verifies the
                provider identity signature, issuer, audience and one-time nonce, and
                requires a recent sign-in. A Google account with the same email address
                is not linked automatically.
              </Text>
              <Group>
                <Button onClick={() => void startLink()} loading={busy}>
                  Link a Google identity
                </Button>
                {busy && (
                  <Button
                    variant="subtle"
                    onClick={() => linkAbortRef.current?.abort()}
                  >
                    Cancel
                  </Button>
                )}
              </Group>
            </>
          )}
          <Text size="xs" c="dimmed">
            To sign in with Google, the identity must already be linked here and browser
            Google sign-in must be configured by the operator.
          </Text>
        </Stack>
      </Paper>

      <Modal
        opened={confirm !== null}
        onClose={() => setConfirm(null)}
        title="Unlink this identity?"
        centered
      >
        <Stack gap="md">
          <Text size="sm">
            You will no longer be able to sign in to this Melodee account with this
            provider. Other verified methods remain unless the server refuses because
            this is your last usable sign-in path.
          </Text>
          <Group justify="flex-end">
            <Button variant="subtle" onClick={() => setConfirm(null)} disabled={busy}>
              Cancel
            </Button>
            <Button color="red" onClick={() => void unlink()} loading={busy}>
              Unlink identity
            </Button>
          </Group>
        </Stack>
      </Modal>
    </Stack>
  );
}
