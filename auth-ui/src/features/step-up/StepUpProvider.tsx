import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import { Alert, Button, List, Modal, Stack, Text } from "@mantine/core";
import { useNavigate } from "react-router";
import { ApiError } from "../../api/client";
import { rememberContinuation } from "../../api/continuation";
import { finishPasskeyStepUp, startPasskeyStepUp } from "../../api/passkeys";
import {
  isWebAuthnSupported,
  serializeAssertionCredential,
  toRequestOptions,
} from "../passkeys/encoding";
import { passkeyErrorMessage } from "../passkeys/errors";
import { useCapabilities } from "../capabilities/useCapabilities";
import { useSession } from "../session/useSession";
import { StepUpContext } from "./step-up-context";
import type { StepUpContextValue, StepUpOutcome } from "./step-up-context";

interface PendingStepUp {
  continuation: string;
  resolve: (outcome: StepUpOutcome) => void;
}

export function StepUpProvider({ children }: { children: ReactNode }) {
  const navigate = useNavigate();
  const { refresh } = useSession();
  const { capabilities } = useCapabilities();
  const [pending, setPending] = useState<PendingStepUp | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const pendingRef = useRef<PendingStepUp | null>(null);

  useEffect(() => {
    pendingRef.current = pending;
  }, [pending]);

  const finish = useCallback((outcome: StepUpOutcome) => {
    const current = pendingRef.current;
    pendingRef.current = null;
    setPending(null);
    setBusy(false);
    setError(null);
    current?.resolve(outcome);
  }, []);

  const promptStepUp = useCallback(
    (continuationPath: string): Promise<StepUpOutcome> =>
      new Promise((resolve) => {
        setError(null);
        setBusy(false);
        setPending({ continuation: continuationPath, resolve });
      }),
    [],
  );

  const passkeyAvailable =
    capabilities?.auth.passkey.enabled === true && isWebAuthnSupported();

  const signInWithPasskey = async () => {
    if (!pending || busy) return;
    setBusy(true);
    setError(null);
    try {
      const options = await startPasskeyStepUp();
      const credential = await navigator.credentials.get({
        publicKey: toRequestOptions(options),
      });
      const payload = serializeAssertionCredential(credential);
      if (!payload) {
        setError("The passkey prompt was cancelled.");
        return;
      }
      await finishPasskeyStepUp(payload);
      // The step-up refreshes the session's freshness window. Rotate the cookie
      // once so the in-memory rotation deadline matches the server again; the
      // response contains no reusable credential.
      await refresh();
      finish("stepped_up");
    } catch (failure) {
      if (
        failure instanceof ApiError &&
        failure.status === 409 &&
        failure.code === "no_passkeys"
      ) {
        setError(
          "No passkey is registered for this account. Sign in again with an email link instead.",
        );
      } else {
        setError(passkeyErrorMessage(failure));
      }
    } finally {
      setBusy(false);
    }
  };

  const useEmail = () => {
    if (!pending) return;
    rememberContinuation(pending.continuation);
    const target = `/auth/login?continue=${encodeURIComponent(pending.continuation)}&reauth=1`;
    finish("redirected");
    navigate(target);
  };

  const value = useMemo<StepUpContextValue>(() => ({ promptStepUp }), [promptStepUp]);

  return (
    <StepUpContext.Provider value={value}>
      {children}
      <Modal
        opened={pending !== null}
        onClose={() => finish("cancelled")}
        title="Confirm it's you"
        centered
        closeOnClickOutside={!busy}
        closeOnEscape={!busy}
      >
        <Stack gap="md">
          <Text size="sm">
            This action needs a recent sign-in. Confirm with a passkey on this device,
            or sign in again with an email link.
          </Text>
          {error && (
            <Alert color="red" role="alert">
              {error}
            </Alert>
          )}
          {capabilities && !capabilities.auth.passkey.enabled && (
            <Text size="sm" c="dimmed">
              Passkeys are not enabled on this Melodee server.
            </Text>
          )}
          {capabilities?.auth.passkey.enabled && !isWebAuthnSupported() && (
            <Text size="sm" c="dimmed">
              This browser does not support passkeys.
            </Text>
          )}
          <Stack gap="xs">
            {passkeyAvailable && (
              <Button onClick={() => void signInWithPasskey()} loading={busy}>
                Use a passkey
              </Button>
            )}
            <Button variant="light" onClick={useEmail} disabled={busy}>
              Email me a sign-in link
            </Button>
            <Button
              variant="subtle"
              onClick={() => finish("cancelled")}
              disabled={busy}
            >
              Cancel
            </Button>
          </Stack>
          <List size="xs" spacing={4} c="dimmed">
            <List.Item>
              A passkey signs you in for this action without sharing your screen lock,
              fingerprint or face data with Melodee.
            </List.Item>
            <List.Item>
              An email link opens a fresh confirmation page; nothing is approved
              automatically.
            </List.Item>
          </List>
        </Stack>
      </Modal>
    </StepUpContext.Provider>
  );
}
