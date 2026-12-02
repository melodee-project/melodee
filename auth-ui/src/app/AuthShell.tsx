import { Container, Group, Paper, Stack, Text, Title } from "@mantine/core";
import type { ReactNode } from "react";

/**
 * Standalone, branded account-access shell. It intentionally contains no
 * administration navigation or application chrome: the Auth UI is the only
 * place a browser session is established.
 */
export function AuthShell({ children }: { children: ReactNode }) {
  return (
    <div className="auth-shell">
      <Container size="sm" py={{ base: "lg", sm: 48 }} w="100%">
        <Stack gap="lg">
          <Group justify="center" align="center" gap="sm" component="header">
            <img
              className="auth-badge"
              src={`${import.meta.env.BASE_URL}assets/brand/melodee-circular-badge.webp`}
              alt=""
              width={52}
              height={52}
            />
            <div>
              <Title order={1} size="h2" className="auth-wordmark">
                Melodee
              </Title>
              <Text size="sm" c="dimmed">
                Account access
              </Text>
            </div>
          </Group>
          <Paper
            withBorder
            p={{ base: "md", sm: "lg" }}
            radius="lg"
            component="main"
            className="auth-card"
          >
            {children}
          </Paper>
          <Stack gap={4} component="footer" className="auth-footer">
            <Text size="xs" c="dimmed" ta="center">
              Melodee never asks you to send a device code, password or one-time link to
              another person.
            </Text>
            <Text size="xs" c="dimmed" ta="center">
              Official Melodee account service
            </Text>
          </Stack>
        </Stack>
      </Container>
    </div>
  );
}
