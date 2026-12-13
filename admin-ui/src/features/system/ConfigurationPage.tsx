import { IconRefresh, IconSettings } from "@tabler/icons-react";
import { getAdminConfiguration } from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import { PageHeader, Panel, Notice, StatusPill } from "../../design-system/layout";
import { AsyncBoundary } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";

export function ConfigurationPage() {
  usePageTitle("System Configuration");
  const configuration = useApiResource(
    (signal) => getAdminConfiguration(signal),
    "admin-configuration",
  );
  const data = configuration.data;

  return (
    <>
      <PageHeader
        title="Configuration"
        description="The effective process configuration. Values are read from the environment at startup; changing them requires a restart. Secrets are shown as configured or absent and are never exposed."
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={configuration.reload}
              pending={configuration.refreshing}
            >
              Refresh
            </Button>
            <LinkButton to="/system/doctor">Run Doctor</LinkButton>
          </>
        }
      />
      <AsyncBoundary
        status={configuration.status}
        error={configuration.error}
        data={data}
        onRetry={configuration.reload}
        loadingLabel="Loading configuration"
        forbiddenCapability="admin_jobs"
        stale={configuration.stale}
        updatedAt={configuration.updatedAt}
      >
        {data ? (
          <div className="stack">
            <Notice tone="info" title="Environment-managed configuration">
              Source: {data.source}. A change requires a process restart. Use System →
              Doctor to validate connectivity and configuration warnings.
            </Notice>
            {data.sections.map((section) => (
              <Panel
                key={section.key}
                title={section.title}
                icon={<IconSettings size={17} />}
                flush
              >
                <div className="table-scroll">
                  <table>
                    <caption>{section.title} configuration values</caption>
                    <thead>
                      <tr>
                        <th scope="col">Variable</th>
                        <th scope="col">State</th>
                        <th scope="col">Effective value</th>
                      </tr>
                    </thead>
                    <tbody>
                      {section.values.map((value) => (
                        <tr key={value.key}>
                          <th scope="row" className="mono">
                            {value.key}
                          </th>
                          <td>
                            <StatusPill
                              tone={value.configured ? "success" : "neutral"}
                              label={value.configured ? "Configured" : "Not set"}
                            />
                          </td>
                          <td>
                            {value.secret ? (
                              <span className="subtle">
                                {value.configured
                                  ? "Redacted secret (configured)"
                                  : "No secret configured"}
                                {value.note ? (
                                  <span className="row-sub">{value.note}</span>
                                ) : null}
                              </span>
                            ) : value.value ? (
                              <span className="mono">{value.value}</span>
                            ) : (
                              <span className="subtle">Default or unset</span>
                            )}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </Panel>
            ))}
          </div>
        ) : null}
      </AsyncBoundary>
    </>
  );
}
