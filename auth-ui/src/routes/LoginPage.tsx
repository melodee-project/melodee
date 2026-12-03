import { useEffect, useRef, useState } from "react";
import type { FormEvent } from "react";
import {
  Alert,
  Anchor,
  Button,
  Divider,
  Group,
  List,
  Paper,
  Stack,
  Text,
  TextInput,
  Title,
} from "@mantine/core";
import { Link, useNavigate, useSearchParams } from "react-router";
import { ApiError } from "../api/client";
import { requestMagicLink } from "../api/auth";
import { GOOGLE_SIGN_IN_START } from "../api/auth";
import {
  clearContinuation,
  consumeContinuation,
  isAdminContinuation,
  rememberContinuation,
  safeContinuation,
} from "../api/continuation";
import { finishPasskeySignIn, startPasskeySignIn } from "../api/passkeys";
import {
  isWebAuthnSupported,
  serializeAssertionCredential,
  toRequestOptions,
} from "../features/passkeys/encoding";
import {
  passkeySignInErrorMessage,
  passkeySignInAlternatives,
} from "../features/passkeys/errors";
import { magicLinkRequestMessage } from "../features/auth/messages";
import { useCapabilities } from "../features/capabilities/useCapabilities";
import { useSession } from "../features/session/useSession";
import { ErrorState, LoadingState } from "../components/feedback";

type Notice = "signed_out" | "already_signed_out" | "reauth" | "google" | "bootstrap";

function readNotice(params: URLSearchParams): Notice | null {
  if (params.get("signedOut") === "1") return "signed_out";
  if (params.get("alreadySignedOut") === "1") return "already_signed_out";
  if (params.get("reauth") === "1") return "reauth";
  if (params.get("google") === "signedin") return "google";
  if (params.get("bootstrap") === "1") return "bootstrap";
  return null;
}

const NOTICE_TEXT: Record<Notice, string> = {
  signed_out: "You have signed out.",
  already_signed_out: "You were already signed out.",
  reauth:
    "Sign in again to complete the sensitive action you started. You will return to that page.",
  google: "You are signed in with Google.",
  bootstrap:
    "Installation bootstrap completed. Add a verified contact or passkey before signing out.",
};

export function LoginPage() {
  const navigate = useNavigate();
  const [params] = useSearchParams();
  const continuation = params.get("continue");
  const [notice] = useState<Notice | null>(() => readNotice(params));
  const [email, setEmail] = useState("");
  const [status, setStatus] = useState<"idle" | "sending" | "sent">("idle");
  const [error, setError] = useState<string | null>(null);
  const [passkeyBusy, setPasskeyBusy] = useState(false);
  const [passkeyError, setPasskeyError] = useState<string | null>(null);
  const [passkeyHint, setPasskeyHint] = useState<string | null>(null);
  const passkeyBusyRef = useRef(false);
  const {
    status: capabilitiesStatus,
    capabilities,
    error: capabilitiesError,
    reload,
  } = useCapabilities();
  const { state: sessionState, markAuthenticated } = useSession();

  useEffect(() => {
    // A fresh navigation without `continue`, or a hostile continuation, must
    // not inherit a stale target from another tab or an earlier flow.
    if (safeContinuation(continuation)) rememberContinuation(continuation);
    else clearContinuation();
  }, [continuation]);

  const submit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (status === "sending") return;
    setStatus("sending");
    setError(null);
    try {
      await requestMagicLink(email.trim());
      setStatus("sent");
    } catch (requestError) {
      setStatus("idle");
      setError(
        requestError instanceof ApiError
          ? magicLinkRequestMessage(requestError)
          : "Sign-in is temporarily unavailable. Try again later.",
      );
    }
  };

  const signInWithPasskey = async () => {
    if (passkeyBusyRef.current) return;
    passkeyBusyRef.current = true;
    setPasskeyBusy(true);
    setPasskeyError(null);
    setPasskeyHint(null);
    try {
      if (!isWebAuthnSupported()) {
        setPasskeyError(
          "This browser does not support passkeys. Use another available method.",
        );
        setPasskeyHint(
          passkeySignInAlternatives(
            new DOMException("unsupported", "NotSupportedError"),
            capabilities?.auth,
          ),
        );
        return;
      }
      const options = await startPasskeySignIn();
      const credential = await navigator.credentials.get({
        publicKey: toRequestOptions(options),
      });
      const payload = serializeAssertionCredential(credential);
      if (!payload) {
        setPasskeyError("Passkey sign-in was cancelled. Nothing was signed in.");
        setPasskeyHint(
          passkeySignInAlternatives(
            new DOMException("cancelled", "AbortError"),
            capabilities?.auth,
          ),
        );
        return;
      }
      const session = await finishPasskeySignIn(payload);
      markAuthenticated(session);
      const target = consumeContinuation();
      if (isAdminContinuation(target)) {
        window.location.assign(target);
        return;
      }
      navigate(target, { replace: true });
    } catch (failure) {
      setPasskeyError(passkeySignInErrorMessage(failure));
      setPasskeyHint(passkeySignInAlternatives(failure, capabilities?.auth));
    } finally {
      passkeyBusyRef.current = false;
      setPasskeyBusy(false);
    }
  };

  const auth = capabilities?.auth;
  const magicLinkEnabled = auth?.magicLink.enabled === true;
  const passkeyEnabled = auth?.passkey.enabled === true;
  const googleBrowserEnabled =
    auth?.google.enabled === true && Boolean(auth.google.browserReturnUrl);
  const googleConfiguredNoBrowser =
    auth?.google.enabled === true && !auth.google.browserReturnUrl;
  const recoveryEnabled = auth?.recovery.enabled === true;
  const bootstrapState = auth?.bootstrap;

  if (capabilitiesStatus === "loading") {
    return <LoadingState label="Checking available sign-in methods…" />;
  }
  if (capabilitiesStatus === "error") {
    return (
      <Stack gap="md">
        <Title order={2}>Sign in to Melodee</Title>
        <ErrorState
          title="Sign-in is temporarily unavailable"
          message="Melodee could not be reached. Check your connection and try again, or contact the server operator if the problem continues."
          onRetry={reload}
        />
        {capabilitiesError?.code === "unsupported_api_contract" && (
          <Alert color="yellow" role="alert">
            This Melodee server is running an incompatible version. Contact the server
            operator.
          </Alert>
        )}
      </Stack>
    );
  }

  const hasAnyMethod =
    magicLinkEnabled ||
    passkeyEnabled ||
    googleBrowserEnabled ||
    recoveryEnabled ||
    bootstrapState === "pending";
  const bootstrapTarget = safeContinuation(continuation);
  const bootstrapHref = bootstrapTarget
    ? `/auth/bootstrap?continue=${encodeURIComponent(bootstrapTarget)}`
    : "/auth/bootstrap";

  return (
    <Stack gap="md">
      <div>
        <Title order={2}>Sign in to Melodee</Title>
        <Text c="dimmed" mt={4}>
          Choose an available method. Opening a one-time link always asks you to confirm
          before signing in.
        </Text>
      </div>

      {notice && (
        <Alert color="teal" role="status">
          {NOTICE_TEXT[notice]}
        </Alert>
      )}

      {sessionState.status === "authenticated" && (
        <Alert color="blue" role="status">
          This browser already has a Melodee session.{" "}
          <Anchor component={Link} to="/auth/account">
            Go to your account
          </Anchor>
          .
        </Alert>
      )}

      {bootstrapState === "pending" && (
        <Paper withBorder p="md" radius="md" component="section">
          <Stack gap="xs">
            <Title order={3} size="h4">
              Set up this Melodee installation
            </Title>
            <Text size="sm">
              This installation is waiting for its first administrator. Continue to the
              secure installation setup and enter the one-time challenge issued by the
              server operator.
            </Text>
            <Group>
              <Button component={Link} to={bootstrapHref}>
                Continue installation setup
              </Button>
            </Group>
          </Stack>
        </Paper>
      )}

      {bootstrapState === "uninitialized" && (
        <Alert color="yellow" role="alert">
          This Melodee installation has no administrator yet. The server operator must
          run the local Melodee installation setup command before anyone can sign in.
        </Alert>
      )}

      {!hasAnyMethod && bootstrapState !== "uninitialized" && (
        <Alert color="yellow" role="alert">
          No browser sign-in method is enabled on this Melodee server. The operator must
          configure email delivery, passkeys, Google, or a pending installation
          bootstrap.
        </Alert>
      )}

      {magicLinkEnabled && (
        <section aria-labelledby="email-sign-in">
          <Title order={3} size="h4" id="email-sign-in" mb="xs">
            Sign in with email
          </Title>
          {status === "sent" && (
            <Alert color="teal" role="status" mb="sm">
              If that address can sign in, a one-time link has been sent. Open the link
              in this browser and confirm it to continue.
            </Alert>
          )}
          {error && (
            <Alert color="red" role="alert" mb="sm">
              {error}
            </Alert>
          )}
          <form onSubmit={submit} noValidate>
            <Stack gap="sm">
              <TextInput
                label="Email address"
                description="Use an email address already verified for your Melodee account."
                type="email"
                name="email"
                autoComplete="email"
                inputMode="email"
                required
                value={email}
                onChange={(event) => setEmail(event.currentTarget.value)}
              />
              <Button type="submit" loading={status === "sending"}>
                {status === "sent" ? "Send another link" : "Send sign-in link"}
              </Button>
            </Stack>
          </form>
        </section>
      )}

      {(passkeyEnabled || googleBrowserEnabled || googleConfiguredNoBrowser) && (
        <>
          {magicLinkEnabled && <Divider label="or" labelPosition="center" />}
          <Stack gap="sm">
            {passkeyEnabled && (
              <Stack gap={4}>
                <Button
                  variant="light"
                  onClick={() => void signInWithPasskey()}
                  loading={passkeyBusy}
                >
                  Sign in with a passkey
                </Button>
                <Text size="xs" c="dimmed">
                  Uses a passkey already registered to your Melodee account on this
                  device or a nearby authenticator.
                </Text>
                {passkeyError && (
                  <Alert color="red" role="alert">
                    <Stack gap={4}>
                      <Text size="sm">{passkeyError}</Text>
                      {passkeyHint && (
                        <Text size="sm" c="dimmed">
                          {passkeyHint}
                        </Text>
                      )}
                    </Stack>
                  </Alert>
                )}
              </Stack>
            )}

            {googleBrowserEnabled && (
              <Stack gap={4}>
                <Button component="a" href={GOOGLE_SIGN_IN_START} variant="light">
                  Continue with Google
                </Button>
                <Text size="xs" c="dimmed">
                  You will continue to Google, then return to this Melodee server. Only
                  a Google identity already linked to a Melodee account can sign in; a
                  matching email address never creates or links an account
                  automatically.
                </Text>
              </Stack>
            )}

            {googleConfiguredNoBrowser && (
              <Alert color="gray" role="status">
                Google is configured for native apps but this server has not set a
                browser return URL, so Google browser sign-in is unavailable.
              </Alert>
            )}
          </Stack>
        </>
      )}

      {recoveryEnabled && <Divider label="account recovery" labelPosition="center" />}

      <List size="sm" spacing={6}>
        {recoveryEnabled && (
          <List.Item>
            Lost access to your sign-in methods?{" "}
            <Anchor component={Link} to="/auth/recovery">
              Recover your account with a verified email
            </Anchor>
            .
          </List.Item>
        )}
        <List.Item>
          <Anchor component={Link} to="/auth/device">
            Approving a device from a terminal?
          </Anchor>{" "}
          Sign in first, then review the exact request.
        </List.Item>
      </List>

      <Group justify="space-between">
        <Text size="xs" c="dimmed">
          Never share a sign-in link or device code with another person.
        </Text>
      </Group>
    </Stack>
  );
}
