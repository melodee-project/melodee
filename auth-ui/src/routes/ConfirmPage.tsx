import { useState } from "react";
import { Alert, Anchor, Button, Stack, Text, Title } from "@mantine/core";
import { Link, useNavigate } from "react-router";
import { ApiError } from "../api/client";
import { consumeContinuation, isAdminContinuation } from "../api/continuation";
import { confirmMagicLink } from "../api/auth";
import { takeConfirmToken } from "../features/auth/confirm-token";
import { confirmMessage } from "../features/auth/messages";
import { useSession } from "../features/session/useSession";

export function ConfirmPage() {
  const navigate = useNavigate();
  const { markAuthenticated } = useSession();
  const [token] = useState<string | null>(() => takeConfirmToken());
  const [status, setStatus] = useState<"idle" | "confirming">("idle");
  const [error, setError] = useState<string | null>(null);

  const confirm = async () => {
    if (!token || status === "confirming") return;
    setStatus("confirming");
    setError(null);
    try {
      const session = await confirmMagicLink(token);
      markAuthenticated(session);
      const target = consumeContinuation();
      if (isAdminContinuation(target)) {
        window.location.assign(target);
        return;
      }
      navigate(target, { replace: true });
    } catch (confirmError) {
      setStatus("idle");
      setError(
        confirmError instanceof ApiError
          ? confirmMessage(confirmError)
          : "The sign-in link could not be confirmed. Request a new link.",
      );
    }
  };

  return (
    <Stack gap="md">
      <div>
        <Title order={2}>Confirm sign-in</Title>
        <Text c="dimmed" mt={4}>
          Opening a link does not sign you in. Confirm only if you requested this link
          and it is for the Melodee account you expect.
        </Text>
      </div>

      {token === null && (
        <Alert color="yellow" role="alert">
          This sign-in link is missing its token, or the page was reloaded after the
          token was cleared. Request a new link.
        </Alert>
      )}

      {error && (
        <Alert color="red" role="alert">
          {error}
        </Alert>
      )}

      <Stack gap="sm">
        <Button
          onClick={() => void confirm()}
          disabled={token === null}
          loading={status === "confirming"}
        >
          Sign in to Melodee
        </Button>
        <Text size="sm" c="dimmed">
          Need a new link?{" "}
          <Anchor component={Link} to="/auth/login">
            Request another sign-in link
          </Anchor>
          .
        </Text>
      </Stack>
    </Stack>
  );
}
