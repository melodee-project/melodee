import { useCallback, useEffect, useReducer, useRef, useState } from "react";
import type { FormEvent, ReactNode } from "react";
import {
  Alert,
  Button,
  Checkbox,
  Code,
  Group,
  Paper,
  Stack,
  Text,
  TextInput,
  Title,
} from "@mantine/core";
import { useNavigate, useSearchParams } from "react-router";
import { useSession } from "../features/session/useSession";
import { useStepUp } from "../features/step-up/useStepUp";
import { ApiError } from "../api/client";
import { rememberContinuation } from "../api/continuation";
import { approveDevice, denyDevice, lookupDevice } from "../api/endpoints";
import { useSignOut } from "../features/auth/useSignOut";
import {
  decisionFailureFor,
  deviceReducer,
  formatUserCode,
  isExpired,
  lookupFailureFor,
  normalizeUserCode,
} from "../features/device/state";
import type {
  DecisionFailure,
  DeviceEnvelope,
  DeviceSnapshot,
} from "../features/device/state";
import { ScopeList } from "../features/device/ScopeList";
import { hasElevatedScope, unknownScopes } from "../features/device/scopes";
import {
  decisionFailureMessage,
  lookupFailureMessage,
} from "../features/auth/messages";

const CLIENT_LABELS: Readonly<Record<string, string>> = {
  "melodee-cli": "Melodee CLI",
};

function initialState(code: string): DeviceEnvelope {
  return {
    state: { phase: "entry", code, failure: null },
    generation: 0,
  };
}

function clientLabel(clientId: string): string {
  return CLIENT_LABELS[clientId] ?? clientId;
}

function expiresText(expiresAtMs: number): string {
  const date = new Date(expiresAtMs);
  return Number.isNaN(date.getTime()) ? "unknown" : date.toLocaleString();
}

function origin(): string {
  return window.location.origin;
}

export function DevicePage() {
  const navigate = useNavigate();
  const [params] = useSearchParams();
  const [initialCode] = useState(() =>
    normalizeUserCode(params.get("userCode") ?? params.get("user_code") ?? ""),
  );
  const [envelope, dispatch] = useReducer(deviceReducer, initialCode, initialState);
  const envelopeRef = useRef(envelope);
  useEffect(() => {
    envelopeRef.current = envelope;
  }, [envelope]);
  const controllerRef = useRef<AbortController | null>(null);
  const activeGenerationRef = useRef<number | null>(null);
  const autoLookupRef = useRef(false);
  const decidingRef = useRef(false);
  const { busy: signOutBusy, error: signOutError, signOut } = useSignOut();
  const session = useSession();
  const { authorized } = session;
  const ensureChecked = session.ensureChecked;
  const sessionStatus = session.state.status;
  const wasAuthenticatedRef = useRef(false);
  const { promptStepUp } = useStepUp();

  const state = envelope.state;
  const snapshot: DeviceSnapshot | null = "snapshot" in state ? state.snapshot : null;
  const code = "code" in state ? state.code : "";

  useEffect(() => {
    void ensureChecked();
  }, [ensureChecked]);

  // A session that ends after this page loaded (sign-out here, in another tab
  // or by revocation) must not leave a previously reviewed device request on
  // screen. A lookup that itself asks for sign-in keeps its explanation.
  useEffect(() => {
    if (sessionStatus === "authenticated") {
      wasAuthenticatedRef.current = true;
      return;
    }
    if (sessionStatus !== "anonymous" || !wasAuthenticatedRef.current) return;
    wasAuthenticatedRef.current = false;
    controllerRef.current?.abort();
    activeGenerationRef.current = null;
    dispatch({ type: "reset" });
  }, [sessionStatus]);

  const lookup = useCallback(
    (rawCode: string) => {
      const code = normalizeUserCode(rawCode);
      if (!code) return;
      controllerRef.current?.abort();
      const controller = new AbortController();
      controllerRef.current = controller;
      const generation = envelopeRef.current.generation + 1;
      activeGenerationRef.current = generation;
      dispatch({ type: "lookupStart", code, generation });
      void (async () => {
        try {
          const approval = await authorized(() =>
            lookupDevice(code, controller.signal),
          );
          if (controller.signal.aborted || activeGenerationRef.current !== generation) {
            return;
          }
          dispatch({ type: "lookupSuccess", generation, approval });
        } catch (error) {
          if (controller.signal.aborted || activeGenerationRef.current !== generation) {
            return;
          }
          if (error instanceof ApiError && error.status === 401) {
            dispatch({
              type: "lookupSignIn",
              generation,
              reason: "session_required",
            });
            return;
          }
          if (
            error instanceof ApiError &&
            error.status === 403 &&
            error.code === "reauthentication_required"
          ) {
            dispatch({
              type: "lookupSignIn",
              generation,
              reason: "recent_auth_required",
            });
            return;
          }
          dispatch({
            type: "lookupFailure",
            generation,
            failure: error instanceof ApiError ? lookupFailureFor(error) : "server",
          });
        } finally {
          if (activeGenerationRef.current === generation) {
            activeGenerationRef.current = null;
            controllerRef.current = null;
          }
        }
      })();
    },
    [authorized],
  );

  useEffect(() => {
    if (!initialCode || autoLookupRef.current) return;
    autoLookupRef.current = true;
    lookup(initialCode);
  }, [initialCode, lookup]);

  useEffect(() => {
    if (state.phase !== "review" || !snapshot) return;
    const remaining = snapshot.expiresAtMs - Date.now();
    if (remaining <= 0) {
      dispatch({ type: "expire" });
      return;
    }
    const timer = window.setTimeout(
      () => dispatch({ type: "expire" }),
      Math.min(remaining, 2_147_483_647),
    );
    return () => window.clearTimeout(timer);
  }, [state.phase, snapshot]);

  const onCodeChange = (raw: string) => {
    controllerRef.current?.abort();
    activeGenerationRef.current = null;
    dispatch({ type: "setCode", code: raw });
  };

  const submitLookup = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    lookup(code);
  };

  const decide = async (decision: "approve" | "deny") => {
    if (state.phase !== "review" || decidingRef.current) return;
    if (isExpired(state.snapshot, Date.now())) {
      dispatch({ type: "expire" });
      return;
    }
    if (
      decision === "approve" &&
      (!state.consent || unknownScopes(state.snapshot.scopes).length > 0)
    ) {
      return;
    }
    decidingRef.current = true;
    const reviewed = state.snapshot;
    dispatch({ type: "decideStart", decision, now: Date.now() });
    try {
      const run = async () => {
        if (decision === "approve") {
          const scopes = await authorized(() =>
            approveDevice(reviewed.userCode, reviewed.clientId, reviewed.scopes),
          );
          dispatch({ type: "decideSuccess", decision, scopes });
        } else {
          await authorized(() => denyDevice(reviewed.userCode));
          dispatch({ type: "decideSuccess", decision, scopes: [] });
        }
      };
      try {
        await run();
      } catch (error) {
        if (
          error instanceof ApiError &&
          error.status === 403 &&
          error.code === "reauthentication_required"
        ) {
          const outcome = await promptStepUp("/auth/device");
          if (outcome === "stepped_up") {
            dispatch({ type: "decideStart", decision, now: Date.now() });
            await run();
            return;
          }
          return;
        }
        throw error;
      }
    } catch (error) {
      if (error instanceof ApiError && error.status === 401) {
        dispatch({ type: "decideSignIn", reason: "session_required" });
      } else {
        dispatch({
          type: "decideFailure",
          failure: error instanceof ApiError ? decisionFailureFor(error) : "ambiguous",
          now: Date.now(),
        });
      }
    } finally {
      decidingRef.current = false;
    }
  };

  const signIn = () => {
    rememberContinuation("/auth/device");
    navigate("/auth/login?continue=%2Fauth%2Fdevice");
  };

  const startOver = () => {
    controllerRef.current?.abort();
    activeGenerationRef.current = null;
    dispatch({ type: "reset" });
    navigate("/auth/device", { replace: true });
  };

  const unknown = snapshot ? unknownScopes(snapshot.scopes) : [];
  const elevated = snapshot ? hasElevatedScope(snapshot.scopes) : false;

  return (
    <Stack gap="md">
      <Group justify="space-between" align="flex-start">
        <div>
          <Title order={2}>Approve a device</Title>
          <Text c="dimmed" mt={4}>
            Enter the code shown by <Code>melodee-cli</Code> and review exactly what it
            is asking for.
          </Text>
        </div>
        {sessionStatus !== "anonymous" && (
          <Button
            variant="subtle"
            size="compact-sm"
            onClick={() => void signOut()}
            loading={signOutBusy}
          >
            Sign out
          </Button>
        )}
      </Group>

      {sessionStatus === "anonymous" && (
        <Alert color="blue" role="status">
          You are not signed in. You can enter a device code to review it, but approving
          or denying it requires sign-in, and the server decides whether the approval is
          permitted.
        </Alert>
      )}

      {signOutError && (
        <Alert color="red" role="alert">
          <Stack gap="sm">
            <Text size="sm">{signOutError}</Text>
            <Group>
              <Button
                size="xs"
                variant="light"
                loading={signOutBusy}
                onClick={() => void signOut()}
              >
                Retry server sign-out
              </Button>
            </Group>
          </Stack>
        </Alert>
      )}

      {state.phase === "signInRequired" ? (
        <SignInRequired reason={state.reason} onSignIn={signIn} />
      ) : state.phase === "approved" ? (
        <ResultPanel
          title="Device approved"
          color="teal"
          message="Return to your terminal. The CLI will collect its credential through the normal polling flow. No credential is shown here."
          onStartOver={startOver}
        >
          {state.grantedScopes.length > 0 && (
            <>
              <Text fw={600}>Granted permissions</Text>
              <ScopeList scopes={state.grantedScopes} />
            </>
          )}
        </ResultPanel>
      ) : state.phase === "denied" ? (
        <ResultPanel
          title="Device denied"
          color="red"
          message="No credential was issued for this request, and denying grants no access. The CLI will report that access was denied."
          onStartOver={startOver}
        />
      ) : state.phase === "ambiguous" ? (
        <Paper withBorder p="md" radius="md">
          <Stack gap="sm">
            <Alert color="yellow" role="alert">
              The result could not be confirmed. The request may already have been{" "}
              {state.decision === "approve" ? "approved" : "denied"}. Check your
              terminal before trying again.
            </Alert>
            <Text size="sm" c="dimmed">
              Do not approve an unsolicited code. If the CLI is still waiting, ask it
              for a new code and start again.
            </Text>
            <Group>
              <Button variant="light" onClick={startOver}>
                Start over
              </Button>
            </Group>
          </Stack>
        </Paper>
      ) : (
        <>
          <Paper withBorder p="md" radius="md">
            <form onSubmit={submitLookup}>
              <Stack gap="sm">
                <TextInput
                  label="Device code"
                  description="Enter the code shown in your terminal. Spaces and dashes are ignored."
                  required
                  value={code}
                  onChange={(event) => onCodeChange(event.currentTarget.value)}
                  autoComplete="one-time-code"
                  autoCapitalize="characters"
                  spellCheck={false}
                  inputMode="text"
                  disabled={state.phase === "deciding"}
                />
                <Button
                  type="submit"
                  loading={state.phase === "lookingUp"}
                  disabled={!normalizeUserCode(code)}
                >
                  Look up request
                </Button>
              </Stack>
            </form>
          </Paper>

          {state.phase === "entry" && state.failure && (
            <Alert color="red" role="alert">
              {lookupFailureMessage(state.failure)}
            </Alert>
          )}

          {(state.phase === "review" || state.phase === "deciding") && snapshot && (
            <ReviewPanel
              snapshot={snapshot}
              consent={state.phase === "review" ? state.consent : false}
              notice={state.phase === "review" ? state.notice : null}
              unknown={unknown}
              elevated={elevated}
              onConsent={(value) => dispatch({ type: "consent", value })}
              onApprove={() => void decide("approve")}
              onDeny={() => void decide("deny")}
              busy={state.phase === "deciding"}
              busyDecision={state.phase === "deciding" ? state.decision : null}
            />
          )}
        </>
      )}
    </Stack>
  );
}

function SignInRequired({
  reason,
  onSignIn,
}: {
  reason: "session_required" | "recent_auth_required";
  onSignIn: () => void;
}) {
  return (
    <Paper withBorder p="md" radius="md">
      <Stack gap="sm">
        <Title order={3}>
          {reason === "recent_auth_required"
            ? "Sign in again to approve"
            : "Sign in to approve this device"}
        </Title>
        <Text size="sm">
          {reason === "recent_auth_required"
            ? "Approving a device requires a recent sign-in. For your security, sign in again, then re-enter the device code. Nothing is approved automatically."
            : "This browser does not have an active Melodee session. Sign in, then re-enter the device code. Nothing is approved automatically."}
        </Text>
        <Group>
          <Button onClick={onSignIn}>Sign in to Melodee</Button>
        </Group>
      </Stack>
    </Paper>
  );
}

function ResultPanel({
  title,
  color,
  message,
  onStartOver,
  children,
}: {
  title: string;
  color: "teal" | "red";
  message: string;
  onStartOver: () => void;
  children?: ReactNode;
}) {
  return (
    <Paper withBorder p="md" radius="md">
      <Stack gap="sm">
        <Alert color={color} role="status" aria-live="polite" aria-atomic="true">
          <Text fw={600}>{title}</Text>
          <Text size="sm">{message}</Text>
        </Alert>
        {children}
        <Group>
          <Button variant="light" onClick={onStartOver}>
            Approve another device
          </Button>
        </Group>
      </Stack>
    </Paper>
  );
}

function ReviewPanel({
  snapshot,
  consent,
  notice,
  unknown,
  elevated,
  onConsent,
  onApprove,
  onDeny,
  busy,
  busyDecision,
}: {
  snapshot: DeviceSnapshot;
  consent: boolean;
  notice: DecisionFailure | null;
  unknown: string[];
  elevated: boolean;
  onConsent: (value: boolean) => void;
  onApprove: () => void;
  onDeny: () => void;
  busy: boolean;
  busyDecision: "approve" | "deny" | null;
}) {
  return (
    <Paper withBorder p="md" radius="md">
      <Stack gap="md">
        <div>
          <Title order={3}>Review this request</Title>
          <Text size="sm" c="dimmed">
            Any change to the device code, client, requested permissions or expiry
            clears this review and requires a new lookup.
          </Text>
        </div>

        {notice && (
          <Alert color="red" role="alert">
            {decisionFailureMessage(notice)}
          </Alert>
        )}

        <Stack gap={6}>
          <Text size="sm">
            <Text span fw={600}>
              Melodee instance:
            </Text>{" "}
            <Code>{origin()}</Code>
          </Text>
          <Text size="sm">
            <Text span fw={600}>
              Account:
            </Text>{" "}
            <Code>{snapshot.accountId}</Code>
          </Text>
          <Text size="sm">
            <Text span fw={600}>
              Client:
            </Text>{" "}
            {clientLabel(snapshot.clientId)} <Code>{snapshot.clientId}</Code>
          </Text>
          <Text size="sm">
            <Text span fw={600}>
              Device code:
            </Text>{" "}
            <Code>{formatUserCode(snapshot.userCode)}</Code>
          </Text>
          <Text size="sm">
            <Text span fw={600}>
              Expires:
            </Text>{" "}
            {expiresText(snapshot.expiresAtMs)}. The server enforces this time.
          </Text>
        </Stack>

        {elevated && (
          <Alert color="orange" role="alert">
            <Text fw={600}>Elevated access requested</Text>
            <Text size="sm">
              This client is asking for permissions that can view or change operational
              or administrative data. Approve only if you trust this request and the CLI
              command that started it.
            </Text>
          </Alert>
        )}

        <div>
          <Text fw={600} mb={4}>
            Requested permissions
          </Text>
          <ScopeList scopes={snapshot.scopes} />
        </div>

        {unknown.length > 0 && (
          <Alert color="red" role="alert">
            This request contains permissions this page does not understand, so approval
            is blocked. You can still deny it.
          </Alert>
        )}

        <Checkbox
          checked={consent}
          onChange={(event) => onConsent(event.currentTarget.checked)}
          disabled={busy || unknown.length > 0}
          label="I reviewed the account, client and permissions above, and I explicitly consent to grant them."
        />

        <Group>
          <Button
            onClick={onApprove}
            disabled={!consent || unknown.length > 0 || busy}
            loading={busyDecision === "approve"}
          >
            Approve device
          </Button>
          <Button
            color="red"
            variant="light"
            onClick={onDeny}
            disabled={busy}
            loading={busyDecision === "deny"}
          >
            Deny
          </Button>
        </Group>
      </Stack>
    </Paper>
  );
}
