import { Badge, Code, Group, List, Stack, Text } from "@mantine/core";
import { describeScope, unknownScopes } from "./scopes";

export function ScopeList({ scopes }: { scopes: readonly string[] }) {
  const unknown = new Set(unknownScopes(scopes));
  return (
    <List spacing="xs" size="sm" center>
      {scopes.map((scope) => {
        const description = describeScope(scope);
        if (!description) {
          return (
            <List.Item key={scope}>
              <Stack gap={2}>
                <Group gap="xs">
                  <Code>{scope}</Code>
                  <Badge color="red" variant="light">
                    Unknown permission
                  </Badge>
                </Group>
                <Text size="sm" c="red">
                  This UI does not understand this permission. Approval is blocked until
                  it can be reviewed.
                </Text>
              </Stack>
            </List.Item>
          );
        }
        return (
          <List.Item key={scope}>
            <Stack gap={2}>
              <Group gap="xs">
                <Text fw={600}>{description.label}</Text>
                <Code>{description.id}</Code>
                {description.elevated && (
                  <Badge color="orange" variant="light">
                    Elevated access
                  </Badge>
                )}
              </Group>
              <Text size="sm" c="dimmed">
                {description.description}
              </Text>
            </Stack>
          </List.Item>
        );
      })}
      {unknown.size > 0 && (
        <List.Item>
          <Text size="sm" c="red">
            {unknown.size === 1
              ? "One requested permission is not supported by this page."
              : `${unknown.size} requested permissions are not supported by this page.`}
          </Text>
        </List.Item>
      )}
    </List>
  );
}
