import { useState } from "react";
import type { FormEvent } from "react";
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
import { enrollContact, listContacts, retireContact } from "../api/account";
import type { Contact } from "../api/account";
import { accountErrorMessage } from "../features/auth/messages";
import { useSessionResource } from "../features/session/useSessionResource";
import { useStepUp } from "../features/step-up/useStepUp";
import {
  EmptyState,
  ErrorState,
  LoadingState,
  SignInRequired,
} from "../components/feedback";

const CONTINUATION = "/auth/account/contacts";

function contactActionMessage(error: unknown): string {
  if (error instanceof ApiError) {
    if (error.status === 409) {
      return "That address cannot be added to this account. It may already be in use or unavailable. Contact the server operator if this is unexpected.";
    }
    if (error.status === 503) {
      return "Email delivery is not configured on this server, so verification email cannot be sent.";
    }
    return accountErrorMessage(error);
  }
  return "The contact could not be added. Try again.";
}

export function ContactsPage() {
  const resource = useSessionResource((signal) => listContacts(signal));
  const { promptStepUp } = useStepUp();
  const [email, setEmail] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<Contact | null>(null);

  const add = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (busy) return;
    const address = email.trim();
    if (!address) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      try {
        await enrollContact(address);
      } catch (failure) {
        if (!isReauthenticationRequired(failure)) throw failure;
        const outcome = await promptStepUp(CONTINUATION);
        if (outcome !== "stepped_up") return;
        await enrollContact(address);
      }
      setNotice(
        "If that address can be enrolled, a verification email has been sent. Open the link in this browser and confirm it.",
      );
      setEmail("");
      resource.reload();
    } catch (failure) {
      setError(contactActionMessage(failure));
    } finally {
      setBusy(false);
    }
  };

  const resend = async (address: string) => {
    if (busy) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      try {
        await enrollContact(address);
      } catch (failure) {
        if (!isReauthenticationRequired(failure)) throw failure;
        const outcome = await promptStepUp(CONTINUATION);
        if (outcome !== "stepped_up") return;
        await enrollContact(address);
      }
      setNotice(
        "If that address can be verified, a new verification email has been sent.",
      );
    } catch (failure) {
      setError(contactActionMessage(failure));
    } finally {
      setBusy(false);
    }
  };

  const retire = async () => {
    if (!confirm || busy) return;
    const target = confirm;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      try {
        await retireContact(target.id);
      } catch (failure) {
        if (!isReauthenticationRequired(failure)) throw failure;
        // Close the consequence dialog before the step-up prompt so only one
        // confirmation surface is on screen.
        setConfirm(null);
        const outcome = await promptStepUp(CONTINUATION);
        if (outcome !== "stepped_up") return;
        await retireContact(target.id);
      }
      setNotice(
        "Contact removed. It can no longer receive sign-in or recovery links, and any pending link for it is no longer valid.",
      );
      setConfirm(null);
      resource.reload();
    } catch (failure) {
      if (
        failure instanceof ApiError &&
        failure.status === 409 &&
        failure.code === "last_usable_path"
      ) {
        setError(
          "This is the last usable sign-in path. Add and verify another email address, passkey or linked identity before removing it.",
        );
        setConfirm(null);
      } else if (failure instanceof ApiError && failure.status === 404) {
        setError("That contact is no longer available. Reload the list and try again.");
        setConfirm(null);
        resource.reload();
      } else {
        setError(
          failure instanceof ApiError
            ? accountErrorMessage(failure)
            : "The contact could not be removed. Try again.",
        );
      }
    } finally {
      setBusy(false);
    }
  };

  if (resource.status === "loading") return <LoadingState label="Loading contacts…" />;
  if (resource.status === "needsSignIn") {
    return <SignInRequired continuation={CONTINUATION} />;
  }
  if (resource.status === "error" || !resource.data) {
    return (
      <ErrorState
        message="Your contacts could not be loaded."
        onRetry={resource.reload}
      />
    );
  }

  return (
    <Stack gap="lg">
      <div>
        <Title order={2}>Contacts</Title>
        <Text c="dimmed" mt={4}>
          A verified email address is a sign-in and recovery path for this account.
          Adding one requires a recent sign-in.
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

      {resource.data.length === 0 ? (
        <EmptyState title="No contacts yet">
          Add a verified email address so you can sign in and recover this account.
        </EmptyState>
      ) : (
        <Paper withBorder p="md" component="section" aria-labelledby="contact-list">
          <Stack gap="sm">
            <Title order={3} size="h4" id="contact-list">
              Email addresses
            </Title>
            <Table striped highlightOnHover>
              <Table.Thead>
                <Table.Tr>
                  <Table.Th>Address</Table.Th>
                  <Table.Th>Status</Table.Th>
                  <Table.Th>Action</Table.Th>
                </Table.Tr>
              </Table.Thead>
              <Table.Tbody>
                {resource.data.map((contact) => (
                  <Table.Tr key={contact.id}>
                    <Table.Td>
                      <Text size="sm">{contact.email}</Text>
                    </Table.Td>
                    <Table.Td>
                      <Badge
                        color={contact.verified ? "teal.9" : "yellow.9"}
                        variant="filled"
                        autoContrast
                      >
                        {contact.verified ? "Verified" : "Unverified"}
                      </Badge>
                    </Table.Td>
                    <Table.Td>
                      <Group gap="xs">
                        {!contact.verified && (
                          <Button
                            size="compact-xs"
                            variant="light"
                            disabled={busy}
                            onClick={() => void resend(contact.email)}
                          >
                            Send verification again
                          </Button>
                        )}
                        <Button
                          size="compact-xs"
                          variant="light"
                          color="red"
                          disabled={busy}
                          onClick={() => setConfirm(contact)}
                        >
                          Remove
                        </Button>
                      </Group>
                    </Table.Td>
                  </Table.Tr>
                ))}
              </Table.Tbody>
            </Table>
            <Text size="xs" c="dimmed">
              Removing a contact requires a recent sign-in. Pending sign-in and recovery
              links for that address stop working, and the server refuses to remove your
              last usable sign-in path.
            </Text>
          </Stack>
        </Paper>
      )}

      <Paper withBorder p="md" component="section" aria-labelledby="add-contact">
        <form onSubmit={add} noValidate>
          <Stack gap="sm">
            <Title order={3} size="h4" id="add-contact">
              Add a contact
            </Title>
            <TextInput
              label="Email address"
              description="Melodee sends a one-time verification link. Opening it does not verify the address until you confirm."
              type="email"
              name="contact-email"
              autoComplete="email"
              inputMode="email"
              required
              value={email}
              onChange={(event) => setEmail(event.currentTarget.value)}
            />
            <Group>
              <Button type="submit" loading={busy}>
                Send verification email
              </Button>
            </Group>
          </Stack>
        </form>
      </Paper>

      <Modal
        opened={confirm !== null}
        onClose={() => setConfirm(null)}
        title="Remove this contact?"
        centered
      >
        <Stack gap="md">
          <Text size="sm">
            {confirm?.email} will no longer be able to receive Melodee sign-in, recovery
            or verification links. Any pending one-time link for this address stops
            working immediately. Other verified methods remain unless the server refuses
            because this is your last usable sign-in path.
          </Text>
          {confirm && !confirm.verified && (
            <Text size="sm" c="dimmed">
              This address was never verified, so it is not currently a sign-in path.
            </Text>
          )}
          <Group justify="flex-end">
            <Button variant="subtle" onClick={() => setConfirm(null)} disabled={busy}>
              Cancel
            </Button>
            <Button color="red" onClick={() => void retire()} loading={busy}>
              Remove contact
            </Button>
          </Group>
        </Stack>
      </Modal>
    </Stack>
  );
}
