import { useState } from "react";
import { Alert, Anchor, Button, Stack, Text, Title } from "@mantine/core";
import { Link } from "react-router";
import { ApiError } from "../api/client";
import { verifyContactToken } from "../api/auth";
import { contactVerifyMessage } from "../features/auth/messages";
import { takeOneTimeToken } from "../features/auth/one-time-token";

export function ContactVerifyPage() {
  const [token] = useState<string | null>(() => takeOneTimeToken("token"));
  const [status, setStatus] = useState<"idle" | "verifying" | "verified">("idle");
  const [error, setError] = useState<string | null>(null);

  const verify = async () => {
    if (!token || status === "verifying" || status === "verified") return;
    setStatus("verifying");
    setError(null);
    try {
      await verifyContactToken(token);
      setStatus("verified");
    } catch (failure) {
      setStatus("idle");
      setError(
        failure instanceof ApiError
          ? contactVerifyMessage(failure)
          : "The email address could not be verified. Request a new verification email.",
      );
    }
  };

  return (
    <Stack gap="md">
      <div>
        <Title order={2}>Verify your email address</Title>
        <Text c="dimmed" mt={4}>
          Opening this link does not verify the address until you confirm it here.
        </Text>
      </div>

      {token === null && (
        <Alert color="yellow" role="alert">
          This verification link is missing its token, or the page was reloaded after
          the token was cleared. Request a new verification email from your account
          contacts page.
        </Alert>
      )}

      {status === "verified" && (
        <Alert color="teal" role="status">
          Email address verified. You can close this page and return to your account.
        </Alert>
      )}

      {error && (
        <Alert color="red" role="alert">
          {error}
        </Alert>
      )}

      <Stack gap="sm">
        <Button
          onClick={() => void verify()}
          disabled={token === null || status === "verified"}
          loading={status === "verifying"}
        >
          Verify this email address
        </Button>
        <Text size="sm" c="dimmed">
          <Anchor component={Link} to="/auth/account/contacts">
            Go to account contacts
          </Anchor>{" "}
          or{" "}
          <Anchor component={Link} to="/auth/login">
            sign in
          </Anchor>
          .
        </Text>
      </Stack>
    </Stack>
  );
}
