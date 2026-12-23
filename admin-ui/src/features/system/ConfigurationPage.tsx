import { useState } from "react";
import { TextInput } from "@mantine/core";
import { IconCheck, IconEdit, IconRefresh, IconSettings } from "@tabler/icons-react";
import { getAdminConfiguration, updateAdminPurgeExtensions } from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { usePageTitle } from "../../shared/usePageTitle";
import { PageHeader, Panel, Notice, StatusPill } from "../../design-system/layout";
import { AsyncBoundary, MutationError } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";
import { useToast } from "../../design-system/Toast";

const PURGE_EXTENSIONS_KEY = "MELODEE_AUTO_INGEST_PURGE_EXTENSIONS";

export function ConfigurationPage() {
  usePageTitle("System Configuration");
  const { notify } = useToast();
  const configuration = useApiResource(
    (signal) => getAdminConfiguration(signal),
    "admin-configuration",
  );
  const data = configuration.data;

  const [editingPurge, setEditingPurge] = useState(false);
  const [purgeDraft, setPurgeDraft] = useState("");
  const savePurge = useMutation((extensions: string) =>
    updateAdminPurgeExtensions(extensions),
  );

  const startEditPurge = (currentValue: string | null | undefined) => {
    setPurgeDraft(currentValue ?? "");
    savePurge.reset();
    setEditingPurge(true);
  };

  const submitPurge = async () => {
    const saved = await savePurge.run(purgeDraft);
    if (!saved) return;
    setEditingPurge(false);
    configuration.reload();
    notify({
      tone: "success",
      title: "Purge extensions saved",
      message: saved.value
        ? `Immediate purge list set to: ${saved.value}`
        : "Immediate purge list cleared.",
    });
  };

  return (
    <>
      <PageHeader
        title="Configuration"
        description="The effective process configuration. Startup environment values require a restart; live-editable settings take effect immediately without restart."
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
              Source: {data.source}. Most settings require a process restart; settings
              marked editable take effect on the next worker scan without a restart. Use
              System → Doctor to validate connectivity and configuration warnings.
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
                      {section.values.map((value) => {
                        const isPurgeRow = value.key === PURGE_EXTENSIONS_KEY;
                        return (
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
                              {isPurgeRow && editingPurge ? (
                                <div className="stack-sm">
                                  <TextInput
                                    aria-label="Inbound purge file extensions"
                                    placeholder="m4b,pdf,resume,blackbeard-album"
                                    value={purgeDraft}
                                    onChange={(event) =>
                                      setPurgeDraft(event.currentTarget.value)
                                    }
                                    onKeyDown={(event) => {
                                      if (event.key === "Enter") {
                                        event.preventDefault();
                                        void submitPurge();
                                      }
                                    }}
                                  />
                                  <div className="tiny subtle">
                                    Comma-separated non-audio extensions (dot optional,
                                    e.g. <code>m4b,pdf,resume,blackbeard-album</code>).
                                    Leave blank to disable.
                                  </div>
                                  {savePurge.error ? (
                                    <MutationError error={savePurge.error} />
                                  ) : null}
                                  <div className="button-row">
                                    <Button
                                      compact
                                      variant="primary"
                                      icon={<IconCheck size={14} />}
                                      pending={savePurge.pending}
                                      onClick={() => void submitPurge()}
                                    >
                                      Save
                                    </Button>
                                    <Button
                                      compact
                                      variant="secondary"
                                      disabled={savePurge.pending}
                                      onClick={() => {
                                        setEditingPurge(false);
                                        savePurge.reset();
                                      }}
                                    >
                                      Cancel
                                    </Button>
                                  </div>
                                </div>
                              ) : value.secret ? (
                                <span className="subtle">
                                  {value.configured
                                    ? "Redacted secret (configured)"
                                    : "No secret configured"}
                                  {value.note ? (
                                    <span className="row-sub">{value.note}</span>
                                  ) : null}
                                </span>
                              ) : (
                                <div
                                  style={{
                                    display: "flex",
                                    alignItems: "center",
                                    justifyContent: "space-between",
                                    gap: 12,
                                  }}
                                >
                                  <div>
                                    {value.value ? (
                                      <span className="mono">{value.value}</span>
                                    ) : (
                                      <span className="subtle">Default or unset</span>
                                    )}
                                    {value.note ? (
                                      <span className="row-sub">{value.note}</span>
                                    ) : null}
                                  </div>
                                  {isPurgeRow ? (
                                    <Button
                                      compact
                                      variant="secondary"
                                      icon={<IconEdit size={14} />}
                                      onClick={() => startEditPurge(value.value)}
                                    >
                                      Edit
                                    </Button>
                                  ) : null}
                                </div>
                              )}
                            </td>
                          </tr>
                        );
                      })}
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
