import { Alert, Button, Group, Loader, Paper, Stack, Text, Title } from "@mantine/core";
import type { ReactNode } from "react";
import { Link } from "react-router";

export function LoadingState({ label }: { label: string }) {
  return (
    <Group role="status" aria-live="polite" gap="sm">
      <Loader size="sm" />
      <Text>{label}</Text>
    </Group>
  );
}

export function ErrorState({
  title = "Something went wrong",
  message,
  onRetry,
}: {
  title?: string;
  message: string;
  onRetry?: () => void;
}) {
  return (
    <Alert color="red" title={title} role="alert">
      <Stack gap="sm">
        <Text size="sm">{message}</Text>
        {onRetry && (
          <Group>
            <Button size="xs" variant="light" onClick={onRetry}>
              Try again
            </Button>
          </Group>
        )}
      </Stack>
    </Alert>
  );
}

export function SignInRequired({
  continuation,
  title = "Sign in to continue",
  message,
}: {
  continuation: string;
  title?: string;
  message?: string;
}) {
  return (
    <Paper withBorder p="md" component="section">
      <Stack gap="sm">
        <Title order={3}>{title}</Title>
        <Text size="sm">
          {message ??
            "This page is private to your Melodee account. Sign in with an available method, then return to the exact page you were using."}
        </Text>
        <Group>
          <Button
            component={Link}
            to={`/auth/login?continue=${encodeURIComponent(continuation)}`}
          >
            Sign in to Melodee
          </Button>
        </Group>
      </Stack>
    </Paper>
  );
}

export function EmptyState({
  title,
  children,
}: {
  title: string;
  children: ReactNode;
}) {
  return (
    <Paper withBorder p="md" component="section">
      <Stack gap={4}>
        <Title order={3} size="h4">
          {title}
        </Title>
        <Text size="sm" c="dimmed">
          {children}
        </Text>
      </Stack>
    </Paper>
  );
}
