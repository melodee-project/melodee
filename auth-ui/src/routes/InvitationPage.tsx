import { useEffect, useRef, useState } from "react";
import {
  Alert,
  Anchor,
  Button,
  Code,
  Group,
  List,
  Paper,
  Stack,
  Text,
  Title,
} from "@mantine/core";
import { Link, useNavigate, useParams, useSearchParams } from "react-router";
import { ApiError, isUnauthorized } from "../api/client";
import { acceptInvitation } from "../api/auth";
import { getAuthPrincipal } from "../api/principal";
import type { Principal } from "../api/principal";
import { useCapabilities } from "../features/capabilities/useCapabilities";
import { useSession } from "../features/session/useSession";
import { LoadingState } from "../components/feedback";

const TOKEN_PATTERN = /^[0-9a-f]{64}$/;

const INVALID_INVITATION =
  "This invitation link is invalid, expired, already used, or was cancelled. Nothing was accepted. Ask the administrator who invited you for a new invitation.";

const CAPABILITY_LABELS: Readonly<Record<string, string>> = {
  admin_jobs: "Manage jobs",
  admin_catalog: "Manage catalog",
  admin_storage: "Manage storage",
  admin_providers: "Manage providers",
  admin_reports: "Read reports",
  admin_accounts: "Manage accounts",
};

type AcceptPhase = "review" | "accepting" | "unusable";
type AcceptedPhase = "checking" | "ready" | "anonymous" | "error";

function capabilityLabel(capability: string): string {
  return CAPABILITY_LABELS[capability] ?? capability;
}

/**
 * Recipient invitation acceptance.
 *
 * The one-time token is never consumed on render, navigation or prefetch; only
 * the explicit Accept button POSTs it. A successful acceptance replaces the
 * history entry with `?accepted=1`, so Back and reload never present a consumed
 * token for a second submission.
 */
export function InvitationPage() {
  const route = useParams();
  const [params] = useSearchParams();
  const navigate = useNavigate();
  const { markAuthenticated } = useSession();
  const { capabilities } = useCapabilities();

  const rawToken = (route.token ?? params.get("token") ?? "").trim().toLowerCase();
  const token = TOKEN_PATTERN.test(rawToken) ? rawToken : null;
  const acceptedParam = params.get("accepted") === "1";
  const [phase, setPhase] = useState<AcceptPhase>("review");
  const [error, setError] = useState<string | null>(null);
  const [acceptedPhase, setAcceptedPhase] = useState<AcceptedPhase>("checking");
  const [principal, setPrincipal] = useState<Principal | null>(null);
  const [acceptedAttempt, setAcceptedAttempt] = useState(0);
  const busyRef = useRef(false);
  const [previousAcceptedKey, setPreviousAcceptedKey] = useState<string | null>(null);
  const acceptedKey = `${acceptedParam ? "1" : "0"}|${acceptedAttempt}`;

  if (previousAcceptedKey !== acceptedKey) {
    setPreviousAcceptedKey(acceptedKey);
    if (acceptedParam) {
      setAcceptedPhase("checking");
      setPrincipal(null);
    }
  }

  useEffect(() => {
    if (!acceptedParam) return;
    const controller = new AbortController();
    getAuthPrincipal(controller.signal)
      .then((loaded) => {
        if (controller.signal.aborted) return;
        setPrincipal(loaded);
        setAcceptedPhase("ready");
      })
      .catch((failure: unknown) => {
        if (controller.signal.aborted) return;
        setAcceptedPhase(isUnauthorized(failure) ? "anonymous" : "error");
      });
    return () => controller.abort();
  }, [acceptedParam, acceptedAttempt]);

  const accept = async () => {
    if (!token || busyRef.current) return;
    busyRef.current = true;
    setPhase("accepting");
    setError(null);
    try {
      const session = await acceptInvitation(token);
      markAuthenticated(session);
      // Remove the one-time token from the address bar and from this history
      // entry before showing any success state.
      navigate("/auth/invite?accepted=1", { replace: true });
    } catch (failure) {
      if (failure instanceof ApiError) {
        if (failure.kind === "network") {
          setPhase("review");
          setError(
            "Could not reach Melodee. Check your connection and try again. The invitation has not been consumed.",
          );
        } else if (failure.status >= 500) {
          setPhase("review");
          setError(
            "Account provisioning is temporarily unavailable. Try again later. The invitation has not been consumed.",
          );
        } else if (failure.status === 429) {
          setPhase("review");
          setError(
            "Too many invitation attempts. Wait a little while and try again. The invitation has not been consumed.",
          );
        } else {
          setPhase("unusable");
          setError(INVALID_INVITATION);
        }
      } else {
        setPhase("review");
        setError(
          "The invitation could not be accepted. Check your connection and try again.",
        );
      }
    } finally {
      busyRef.current = false;
    }
  };

  if (acceptedParam) {
    return (
      <AcceptedInvitation
        phase={acceptedPhase}
        principal={principal}
        onRetry={() => setAcceptedAttempt((value) => value + 1)}
      />
    );
  }

  if (phase === "unusable") {
    return (
      <Stack gap="md">
        <Title order={2}>Invitation</Title>
        <Alert color="yellow" role="alert">
          {error ?? INVALID_INVITATION}
        </Alert>
        <Text size="sm" c="dimmed">
          Invitations are single-use. An administrator can provision a new account
          invitation if this one cannot be used.
        </Text>
        <Anchor component={Link} to="/auth/login">
          Go to sign in
        </Anchor>
      </Stack>
    );
  }

  if (rawToken === "") {
    return (
      <Stack gap="md">
        <Title order={2}>Invitation</Title>
        <Alert color="yellow" role="alert">
          This page needs a one-time invitation token. Open the link from your
          administrator, or append the token to <Code>/auth/invite?token=…</Code>.
        </Alert>
        <Text size="sm" c="dimmed">
          Nothing has been sent to the server. Never share an invitation token with
          anyone else.
        </Text>
        <Anchor component={Link} to="/auth/login">
          Go to sign in
        </Anchor>
      </Stack>
    );
  }

  if (!token) {
    return (
      <Stack gap="md">
        <Title order={2}>Invitation</Title>
        <Alert color="yellow" role="alert">
          That invitation token does not have the expected format. A Melodee invitation
          token is 64 hexadecimal characters. Nothing was sent to the server.
        </Alert>
        <Text size="sm" c="dimmed">
          Check that you copied the complete token, or ask the administrator who invited
          you for a new invitation.
        </Text>
        <Anchor component={Link} to="/auth/login">
          Go to sign in
        </Anchor>
      </Stack>
    );
  }

  const canAddEmail = capabilities?.auth.magicLink.enabled === true;
  const canAddPasskey =
    capabilities?.auth.passkey.enabled === true &&
    capabilities.auth.passkey.protectedStorageWritable;
  const recoveryEnabled = capabilities?.auth.recovery.enabled === true;

  return (
    <Stack gap="md">
      <div>
        <Title order={2}>Accept your Melodee invitation</Title>
        <Text c="dimmed" mt={4}>
          A Melodee administrator provisioned an account for you and issued this
          one-time invitation.
        </Text>
      </div>

      <Alert color="yellow" role="alert">
        Accepting consumes the token and gives this browser one ordinary Melodee
        session. It does not create a password or show any credential.
      </Alert>

      <Paper withBorder p="md" component="section" aria-labelledby="invitation-effects">
        <Stack gap="sm">
          <Title order={3} size="h4" id="invitation-effects">
            What accepting does
          </Title>
          <List size="sm" spacing={6}>
            <List.Item>
              The one-time token is consumed and cannot be used again.
            </List.Item>
            <List.Item>
              This browser receives an API-owned HttpOnly Melodee session cookie.
            </List.Item>
            <List.Item>
              You should add a durable sign-in method — a verified email address or a
              passkey — before you rely on the account.
            </List.Item>
            <List.Item>
              Melodee shows the account name and capability grants only after you
              accept; the invitation token itself does not contain them. Confirm the
              invitation with the administrator if you do not recognise it.
            </List.Item>
          </List>
        </Stack>
      </Paper>

      {error && (
        <Alert color="red" role="alert">
          {error}
        </Alert>
      )}

      <Group>
        <Button onClick={() => void accept()} loading={phase === "accepting"}>
          Accept invitation
        </Button>
        <Anchor component={Link} to="/auth/login">
          Decline and go to sign in
        </Anchor>
      </Group>

      <Text size="xs" c="dimmed">
        Never share this invitation link or token. Melodee support will not ask for it.
      </Text>

      <Stack gap={4}>
        <Text size="xs" c="dimmed">
          After accepting, you will be guided to add a durable sign-in method before
          continuing.
        </Text>
        <Text size="xs" c="dimmed">
          {canAddEmail || canAddPasskey
            ? "Email and passkey enrollment availability is decided by the server, not by this page."
            : "No durable method is currently available on this server; the operator must configure email delivery or writable protected storage."}
          {recoveryEnabled
            ? " Account recovery is available after verifying an email address."
            : " Account recovery is unavailable until email delivery is configured."}
        </Text>
      </Stack>
    </Stack>
  );
}

function AcceptedInvitation({
  phase,
  principal,
  onRetry,
}: {
  phase: AcceptedPhase;
  principal: Principal | null;
  onRetry: () => void;
}) {
  const { capabilities } = useCapabilities();
  const canAddEmail = capabilities?.auth.magicLink.enabled === true;
  const canAddPasskey =
    capabilities?.auth.passkey.enabled === true &&
    capabilities.auth.passkey.protectedStorageWritable;
  const recoveryEnabled = capabilities?.auth.recovery.enabled === true;

  if (phase === "checking") {
    return <LoadingState label="Confirming your Melodee session…" />;
  }

  if (phase === "anonymous") {
    return (
      <Stack gap="md">
        <Title order={2}>Invitation</Title>
        <Alert color="yellow" role="alert">
          No active Melodee session was found in this browser. If you already accepted
          this invitation in another browser, sign in there. Otherwise ask the
          administrator for a new invitation.
        </Alert>
        <Anchor component={Link} to="/auth/login">
          Go to sign in
        </Anchor>
      </Stack>
    );
  }

  if (phase === "error" || !principal) {
    return (
      <Stack gap="md">
        <Title order={2}>Invitation accepted</Title>
        <Alert color="yellow" role="alert">
          Your account details could not be loaded. If this browser has a session, you
          can retry or continue to your account.
        </Alert>
        <Group>
          <Button variant="light" onClick={onRetry}>
            Try again
          </Button>
          <Button component={Link} to="/auth/account">
            Continue to your account
          </Button>
        </Group>
      </Stack>
    );
  }

  const capabilitiesList = principal.capabilities;

  return (
    <Stack gap="md">
      <div>
        <Title order={2}>Invitation accepted</Title>
        <Text c="dimmed" mt={4}>
          You are signed in as {principal.displayName}.
        </Text>
      </div>

      <Alert color="teal" role="status">
        The one-time invitation token was consumed. It has been removed from the address
        bar and cannot be used again.
      </Alert>

      <Paper withBorder p="md" component="section" aria-labelledby="invitation-account">
        <Stack gap="sm">
          <Title order={3} size="h4" id="invitation-account">
            Account and capabilities
          </Title>
          <Text size="sm">
            <Text span fw={600}>
              Account:
            </Text>{" "}
            {principal.displayName} <Code>{principal.accountId}</Code>
          </Text>
          {capabilitiesList.length === 0 ? (
            <Text size="sm">
              Listener account: no administrative capabilities were granted.
            </Text>
          ) : (
            <List size="sm" spacing={4}>
              {capabilitiesList.map((capability) => (
                <List.Item key={capability}>
                  {capabilityLabel(capability)} <Code>{capability}</Code>
                </List.Item>
              ))}
            </List>
          )}
        </Stack>
      </Paper>

      <Paper withBorder p="md" component="section" aria-labelledby="invitation-durable">
        <Stack gap="sm">
          <Title order={3} size="h4" id="invitation-durable">
            Before you continue: add a durable sign-in method
          </Title>
          <Text size="sm">
            This invitation session is not a durable sign-in method. Add and prove one
            of these before relying on the account.
          </Text>
          <List size="sm" spacing={6}>
            <List.Item>
              <Text span fw={600}>
                Verified email:
              </Text>{" "}
              {canAddEmail
                ? "Add an address, then open and confirm the verification link. This enables email sign-in and account recovery."
                : "Unavailable until the operator configures email delivery."}
            </List.Item>
            <List.Item>
              <Text span fw={600}>
                Passkey:
              </Text>{" "}
              {canAddPasskey
                ? "Add a passkey on this device or a security key. Passkeys do not depend on email delivery."
                : "Unavailable until the operator configures WebAuthn and writable protected storage."}
            </List.Item>
            <List.Item>
              <Text span fw={600}>
                Account recovery:
              </Text>{" "}
              {recoveryEnabled
                ? "Available after an email address is verified."
                : "Unavailable until email delivery is configured."}
            </List.Item>
          </List>
          <Group>
            {canAddEmail && (
              <Button
                component={Link}
                to="/auth/account/contacts"
                variant="light"
                size="compact-sm"
              >
                Add a verified email
              </Button>
            )}
            {canAddPasskey && (
              <Button
                component={Link}
                to="/auth/account/passkeys"
                variant="light"
                size="compact-sm"
              >
                Add a passkey
              </Button>
            )}
            <Button component={Link} to="/auth/account" size="compact-sm">
              Continue to your account
            </Button>
          </Group>
        </Stack>
      </Paper>
    </Stack>
  );
}
