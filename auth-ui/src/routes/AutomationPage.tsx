import { useEffect, useRef, useState } from "react";
import type { FormEvent } from "react";
import {
  Alert,
  Badge,
  Button,
  Checkbox,
  Code,
  Group,
  List,
  Modal,
  Paper,
  Select,
  Stack,
  Table,
  Text,
  Textarea,
  TextInput,
  Title,
} from "@mantine/core";
import { ApiError, isReauthenticationRequired } from "../api/client";
import {
  issueAutomationToken,
  listAutomationTokens,
  revokeAutomationToken,
} from "../api/account";
import type {
  AutomationScope,
  AutomationToken,
  AutomationTokenIssued,
} from "../api/account";
import { accountErrorMessage } from "../features/auth/messages";
import { useSessionResource } from "../features/session/useSessionResource";
import { useStepUp } from "../features/step-up/useStepUp";
import {
  EmptyState,
  ErrorState,
  LoadingState,
  SignInRequired,
} from "../components/feedback";

const CONTINUATION = "/auth/account/automation";

const SCOPE_DETAILS: Readonly<
  Record<AutomationScope, { label: string; description: string; elevated: boolean }>
> = {
  "catalog.read": {
    label: "Read the music catalog",
    description: "Browse artists, releases, tracks and search results.",
    elevated: false,
  },
  "catalog.favorite.write": {
    label: "Change favorites",
    description: "Add or remove this account's favorite tracks.",
    elevated: false,
  },
  "playback.report": {
    label: "Report playback",
    description: "Send play events that update listening history and statistics.",
    elevated: false,
  },
  "reporting.read": {
    label: "Read reports",
    description: "Read aggregate catalog, ingestion, provider and quality reports.",
    elevated: true,
  },
  "operations.read": {
    label: "Read operations",
    description:
      "Read jobs, schedules, storage and operational status. Requires the matching account capability.",
    elevated: true,
  },
  "operations.write": {
    label: "Change operations",
    description:
      "Start, cancel or retry jobs and change operational controls. Requires the matching account capability.",
    elevated: true,
  },
  "catalog.admin.read": {
    label: "Read catalog administration",
    description:
      "Read administrative catalog review data. Requires the matching account capability.",
    elevated: true,
  },
  "catalog.admin.write": {
    label: "Change catalog administration",
    description:
      "Apply administrative catalog changes. Requires the matching account capability.",
    elevated: true,
  },
};

const SCOPES = Object.keys(SCOPE_DETAILS) as AutomationScope[];

const EXPIRY_OPTIONS = [
  { value: "7", label: "7 days" },
  { value: "30", label: "30 days" },
  { value: "90", label: "90 days" },
  { value: "365", label: "365 days" },
];

function timestamp(millis: number | null | undefined): string {
  if (millis === null || millis === undefined) return "Never";
  const date = new Date(millis);
  return Number.isNaN(date.getTime()) ? "Unknown" : date.toLocaleString();
}

function isActive(token: AutomationToken): boolean {
  return !token.revoked && token.expiresAtMillis > Date.now();
}

export function AutomationPage() {
  const resource = useSessionResource((signal) => listAutomationTokens(signal));
  const { promptStepUp } = useStepUp();
  const [name, setName] = useState("");
  const [purpose, setPurpose] = useState("");
  const [expiry, setExpiry] = useState("30");
  const [scopes, setScopes] = useState<AutomationScope[]>(["catalog.read"]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [issued, setIssued] = useState<AutomationTokenIssued | null>(null);
  const [issuedPurpose, setIssuedPurpose] = useState("");
  const [copied, setCopied] = useState(false);
  const [revokeTarget, setRevokeTarget] = useState<AutomationToken | null>(null);
  const secretRef = useRef<HTMLTextAreaElement | null>(null);

  useEffect(() => {
    if (!issued) return;
    // Best-effort: do not keep the secret in component state longer than the
    // reveal interaction. Closing the modal and unmounting both clear it.
    const clear = () => setIssued(null);
    window.addEventListener("pagehide", clear);
    return () => window.removeEventListener("pagehide", clear);
  }, [issued]);

  const toggleScope = (scope: AutomationScope, checked: boolean) => {
    setScopes((current) =>
      checked
        ? [...current.filter((item) => item !== scope), scope]
        : current.filter((item) => item !== scope),
    );
  };

  const createToken = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (busy) return;
    setError(null);
    setNotice(null);
    if (name.trim() === "" || purpose.trim() === "") {
      setError("Give the credential a name and a purpose.");
      return;
    }
    if (scopes.length === 0) {
      setError("Select at least one scope. A credential with no scope is unusable.");
      return;
    }
    const days = Number.parseInt(expiry, 10);
    if (!Number.isFinite(days) || days < 1 || days > 366) {
      setError("Choose an expiry between 1 and 366 days.");
      return;
    }
    const request = {
      name: name.trim(),
      purpose: purpose.trim(),
      expiresAtMillis: Date.now() + days * 24 * 60 * 60 * 1_000,
      scopes,
    };
    setBusy(true);
    try {
      let created: AutomationTokenIssued;
      try {
        created = await issueAutomationToken(request);
      } catch (failure) {
        if (!isReauthenticationRequired(failure)) throw failure;
        const outcome = await promptStepUp(CONTINUATION);
        if (outcome !== "stepped_up") return;
        created = await issueAutomationToken(request);
      }
      setIssued(created);
      setIssuedPurpose(request.purpose);
      setCopied(false);
      setName("");
      setPurpose("");
      setScopes(["catalog.read"]);
      resource.reload();
    } catch (failure) {
      if (
        failure instanceof ApiError &&
        failure.status === 422 &&
        failure.code === "invalid_automation_token"
      ) {
        setError(
          "The server rejected the credential name, purpose, expiry or selected scopes. Check them and try again.",
        );
      } else {
        setError(
          failure instanceof ApiError
            ? accountErrorMessage(failure)
            : "The automation credential could not be created. Try again.",
        );
      }
    } finally {
      setBusy(false);
    }
  };

  const copySecret = async () => {
    if (!issued) return;
    try {
      await navigator.clipboard.writeText(issued.token);
      setCopied(true);
    } catch {
      secretRef.current?.focus();
      secretRef.current?.select();
      setCopied(false);
      setError(
        "Clipboard access was blocked. The secret is selected; copy it manually before closing this dialog.",
      );
    }
  };

  const closeReveal = () => {
    setIssued(null);
    setIssuedPurpose("");
    setCopied(false);
  };

  const revoke = async () => {
    if (!revokeTarget || busy) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      try {
        await revokeAutomationToken(revokeTarget.id);
      } catch (failure) {
        if (!isReauthenticationRequired(failure)) throw failure;
        const outcome = await promptStepUp(CONTINUATION);
        if (outcome !== "stepped_up") return;
        await revokeAutomationToken(revokeTarget.id);
      }
      setNotice("Automation credential revoked. Any script using it will be denied.");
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

  if (resource.status === "loading") {
    return <LoadingState label="Loading automation credentials…" />;
  }
  if (resource.status === "needsSignIn") {
    return <SignInRequired continuation={CONTINUATION} />;
  }
  if (resource.status === "error" || !resource.data) {
    return (
      <ErrorState
        message="Automation credentials could not be loaded."
        onRetry={resource.reload}
      />
    );
  }

  return (
    <Stack gap="lg">
      <div>
        <Title order={2}>Automation credentials</Title>
        <Text c="dimmed" mt={4}>
          Scoped credentials for scripts and unattended tools. They are separate from
          browser sessions and can be revoked at any time. The secret is shown once.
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
        <EmptyState title="No automation credentials">
          Create one only for a specific script or task, with the smallest scope set it
          needs and a short expiry.
        </EmptyState>
      ) : (
        <Paper withBorder p="md" component="section" aria-labelledby="token-list">
          <Stack gap="sm">
            <Title order={3} size="h4" id="token-list">
              Issued credentials
            </Title>
            <Table striped>
              <Table.Thead>
                <Table.Tr>
                  <Table.Th>Name</Table.Th>
                  <Table.Th>Scopes</Table.Th>
                  <Table.Th>Expires</Table.Th>
                  <Table.Th>Last used</Table.Th>
                  <Table.Th>Status</Table.Th>
                  <Table.Th>Action</Table.Th>
                </Table.Tr>
              </Table.Thead>
              <Table.Tbody>
                {resource.data.map((token) => (
                  <Table.Tr key={token.id}>
                    <Table.Td>
                      <Text size="sm" fw={500}>
                        {token.name}
                      </Text>
                      <Text size="xs" c="dimmed">
                        {token.purpose}
                      </Text>
                    </Table.Td>
                    <Table.Td>
                      <Stack gap={2}>
                        {token.scopes.map((scope) => (
                          <Code key={scope} style={{ fontSize: "0.72rem" }}>
                            {scope}
                          </Code>
                        ))}
                      </Stack>
                    </Table.Td>
                    <Table.Td>
                      <Text size="xs">{timestamp(token.expiresAtMillis)}</Text>
                    </Table.Td>
                    <Table.Td>
                      <Text size="xs">{timestamp(token.lastUsedAtMillis)}</Text>
                    </Table.Td>
                    <Table.Td>
                      <Badge variant="light" color={isActive(token) ? "teal" : "gray"}>
                        {token.revoked
                          ? "Revoked"
                          : token.expiresAtMillis <= Date.now()
                            ? "Expired"
                            : "Active"}
                      </Badge>
                    </Table.Td>
                    <Table.Td>
                      {!token.revoked && (
                        <Button
                          size="compact-xs"
                          variant="light"
                          color="red"
                          disabled={busy}
                          onClick={() => setRevokeTarget(token)}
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

      <Paper withBorder p="md" component="section" aria-labelledby="create-token">
        <form onSubmit={createToken} noValidate>
          <Stack gap="md">
            <Title order={3} size="h4" id="create-token">
              Create a credential
            </Title>
            <Text size="sm">
              The new credential is displayed once after creation. Melodee stores only a
              digest and cannot show it again.
            </Text>
            <TextInput
              label="Name"
              description="A recognisable label, such as “Nightly library report”."
              maxLength={200}
              required
              value={name}
              onChange={(event) => setName(event.currentTarget.value)}
            />
            <Textarea
              label="Purpose"
              description="What this credential is for and where it is stored."
              maxLength={500}
              minRows={2}
              required
              value={purpose}
              onChange={(event) => setPurpose(event.currentTarget.value)}
            />
            <Select
              label="Expiry"
              description="Choose the shortest lifetime that works. The server caps lifetime at 366 days."
              data={EXPIRY_OPTIONS}
              value={expiry}
              onChange={(value) => setExpiry(value ?? "30")}
              allowDeselect={false}
            />
            <Stack gap={6}>
              <Text size="sm" fw={500}>
                Scopes
              </Text>
              <Text size="xs" c="dimmed">
                A credential can never exceed this account&apos;s grants. Elevated
                scopes require the matching server-side account capability and may be
                refused.
              </Text>
              <List listStyleType="none" spacing={8}>
                {SCOPES.map((scope) => {
                  const detail = SCOPE_DETAILS[scope];
                  return (
                    <List.Item key={scope}>
                      <Checkbox
                        checked={scopes.includes(scope)}
                        onChange={(event) =>
                          toggleScope(scope, event.currentTarget.checked)
                        }
                        label={
                          <span>
                            <Code style={{ fontSize: "0.72rem" }}>{scope}</Code> —{" "}
                            {detail.label}
                            {detail.elevated && (
                              <Badge
                                size="xs"
                                variant="light"
                                color="yellow"
                                ml={6}
                                aria-label="Elevated scope"
                              >
                                Elevated
                              </Badge>
                            )}
                          </span>
                        }
                        description={detail.description}
                      />
                    </List.Item>
                  );
                })}
              </List>
            </Stack>
            <Group>
              <Button type="submit" loading={busy}>
                Create credential
              </Button>
            </Group>
          </Stack>
        </form>
      </Paper>

      <Modal
        opened={issued !== null}
        onClose={closeReveal}
        title="Copy this credential now"
        centered
        closeOnClickOutside={false}
      >
        <Stack gap="md">
          <Alert color="yellow" role="alert">
            This secret is shown only once and cannot be recovered. Store it in the
            script&apos;s secret manager, never in a URL, chat, ticket, log or the
            browser&apos;s storage.
          </Alert>
          {issued && (
            <>
              <Textarea
                label="Automation credential"
                description={`Purpose: ${issuedPurpose}. Expires ${timestamp(issued.expiresAtMillis)}.`}
                value={issued.token}
                readOnly
                autosize
                minRows={3}
                ref={secretRef}
                onFocus={(event) => event.currentTarget.select()}
                styles={{ input: { fontFamily: "monospace" } }}
              />
              <Text size="xs" c="dimmed">
                Scopes: {issued.scopes.join(", ")}
              </Text>
            </>
          )}
          {copied && (
            <Text size="sm" c="teal" role="status">
              Copied to the clipboard.
            </Text>
          )}
          <Group justify="flex-end">
            <Button variant="light" onClick={() => void copySecret()}>
              Copy secret
            </Button>
            <Button onClick={closeReveal}>Done</Button>
          </Group>
        </Stack>
      </Modal>

      <Modal
        opened={revokeTarget !== null}
        onClose={() => setRevokeTarget(null)}
        title="Revoke this credential?"
        centered
      >
        <Stack gap="md">
          <Text size="sm">
            Any script using{" "}
            {revokeTarget ? `“${revokeTarget.name}”` : "this credential"} will be denied
            immediately. This cannot be undone.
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
