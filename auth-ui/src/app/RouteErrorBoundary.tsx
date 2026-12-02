import { Component } from "react";
import type { ReactNode } from "react";
import { Alert, Button, Stack, Text, Title } from "@mantine/core";

interface Props {
  children: ReactNode;
}

interface State {
  failed: boolean;
}

/**
 * Route-level failure boundary for lazy chunks and render failures. A chunk that
 * fails to download (offline, cache miss, deploy in progress) must not leave a
 * blank page: the operator gets an explicit, branded retry that performs one
 * document reload. It never suppresses or rethrows silently.
 */
export class RouteErrorBoundary extends Component<Props, State> {
  override state: State = { failed: false };

  static getDerivedStateFromError(): State {
    return { failed: true };
  }

  private reload = () => {
    window.location.reload();
  };

  override render() {
    if (!this.state.failed) return this.props.children;
    return (
      <Stack gap="sm">
        <Title order={2}>This page could not be loaded</Title>
        <Alert color="red" role="alert">
          <Text size="sm">
            Part of the Melodee account service did not load. Check your connection,
            then reload the page.
          </Text>
        </Alert>
        <div>
          <Button variant="light" onClick={this.reload}>
            Reload page
          </Button>
        </div>
      </Stack>
    );
  }
}
