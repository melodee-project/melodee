import { Anchor, Stack, Text, Title } from "@mantine/core";
import { Link } from "react-router";

export function NotFoundPage() {
  return (
    <Stack gap="sm">
      <Title order={2}>Page not found</Title>
      <Text>This address is not part of the Melodee account service.</Text>
      <Anchor component={Link} to="/auth/login">
        Go to sign in
      </Anchor>
    </Stack>
  );
}
