import { useState } from "react";
import { useNavigate } from "react-router";
import { TextInput } from "@mantine/core";
import { IconKey, IconPlus } from "@tabler/icons-react";
import { issueAutomationToken } from "../../api/endpoints";
import type { AutomationScope, AutomationTokenIssued } from "../../api/types";
import { useMutation } from "../../shared/useMutation";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import { PageHeader, Panel, Notice, KeyValueList } from "../../design-system/layout";
import { MutationError } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";
import { AUTOMATION_SCOPE_LABELS } from "../../shared/status";

const SCOPES: AutomationScope[] = [
  "catalog.read",
  "catalog.favorite.write",
  "playback.report",
  "reporting.read",
  "operations.read",
  "operations.write",
  "catalog.admin.read",
  "catalog.admin.write",
];

function toLocalInput(ms: number): string {
  const date = new Date(ms);
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

export function AutomationIssuePage() {
  usePageTitle("Issue Automation Credential");
  const navigate = useNavigate();
  const [name, setName] = useState("");
  const [purpose, setPurpose] = useState("");
  const [expiry, setExpiry] = useState(() =>
    toLocalInput(Date.now() + 90 * 24 * 60 * 60 * 1000),
  );
  const [scopes, setScopes] = useState<AutomationScope[]>(["reporting.read"]);
  const [attempted, setAttempted] = useState(false);
  const mutation = useMutation(
    (input: {
      name: string;
      purpose: string;
      expiresAtMillis: number;
      scopes: AutomationScope[];
    }) => issueAutomationToken(input),
  );
  const { notify } = useToast();
  const [now] = useState(() => Date.now());
  const expiryMs = expiry ? new Date(expiry).getTime() : Number.NaN;
  const invalid =
    name.trim().length === 0 ||
    purpose.trim().length === 0 ||
    !Number.isFinite(expiryMs) ||
    expiryMs <= now ||
    scopes.length === 0;

  return (
    <>
      <PageHeader
        title="Issue Automation Credential"
        description="Create a named, expiring Personal Access Token (PAT) with explicit least-privilege scopes. The token is returned once in the next view."
        actions={
          <LinkButton to="/integrations/automation">Back to credentials</LinkButton>
        }
      />
      <div className="split">
        <Panel title="Credential details" icon={<IconKey size={17} />}>
          <div className="form-grid">
            <div className="field">
              <label htmlFor="token-name">
                Name <span className="field-required">*</span>
              </label>
              <TextInput
                id="token-name"
                value={name}
                onChange={(event) => setName(event.currentTarget.value)}
                maxLength={200}
                aria-required="true"
                aria-invalid={attempted && name.trim() === "" ? true : undefined}
              />
            </div>
            <div className="field">
              <label htmlFor="token-purpose">
                Purpose <span className="field-required">*</span>
              </label>
              <TextInput
                id="token-purpose"
                value={purpose}
                onChange={(event) => setPurpose(event.currentTarget.value)}
                maxLength={500}
                aria-required="true"
                aria-invalid={attempted && purpose.trim() === "" ? true : undefined}
              />
            </div>
            <div className="field">
              <label htmlFor="token-expiry">
                Expiry (local time) <span className="field-required">*</span>
              </label>
              <input
                id="token-expiry"
                type="datetime-local"
                value={expiry}
                onChange={(event) => setExpiry(event.target.value)}
                aria-required="true"
                style={{
                  minHeight: 36,
                  border: "1px solid var(--border-control)",
                  borderRadius: 6,
                  padding: "6px 8px",
                  background: "var(--surface)",
                  color: "var(--text)",
                }}
              />
              <small>
                Must be in the future. UTC value sent:{" "}
                {Number.isFinite(expiryMs)
                  ? new Date(expiryMs).toISOString()
                  : "invalid"}
                . Maximum lifetime accepted by the server is 366 days.
              </small>
            </div>
          </div>
          <fieldset className="fieldset" style={{ marginTop: 8 }}>
            <legend style={{ fontWeight: 650, fontSize: 13, marginBottom: 6 }}>
              Scopes <span className="field-required">*</span>
            </legend>
            <div className="grid2">
              {SCOPES.map((scope) => (
                <label className="checkline" key={scope}>
                  <input
                    type="checkbox"
                    checked={scopes.includes(scope)}
                    onChange={(event) => {
                      setScopes((current) =>
                        event.target.checked
                          ? [...current, scope]
                          : current.filter((item) => item !== scope),
                      );
                    }}
                  />
                  <span>
                    <strong>{AUTOMATION_SCOPE_LABELS[scope] ?? scope}</strong>
                    <span className="cell-sub mono">{scope}</span>
                  </span>
                </label>
              ))}
            </div>
          </fieldset>
          {mutation.error ? <MutationError error={mutation.error} /> : null}
          {attempted && invalid ? (
            <Notice tone="warning" title="Credential is incomplete">
              Provide a name, purpose, at least one scope and a future expiry. No token
              was issued.
            </Notice>
          ) : null}
          <div className="button-row" style={{ marginTop: 12 }}>
            <Button
              variant="primary"
              icon={<IconPlus size={15} />}
              pending={mutation.pending}
              onClick={async () => {
                setAttempted(true);
                if (invalid) return;
                const result: AutomationTokenIssued | null = await mutation.run({
                  name: name.trim(),
                  purpose: purpose.trim(),
                  expiresAtMillis: expiryMs,
                  scopes,
                });
                if (result) {
                  notify({
                    tone: "success",
                    title: "Automation credential issued",
                    message: "The secret is displayed once in the next view.",
                  });
                  navigate("/integrations/automation?state=issued", {
                    state: { issued: result },
                  });
                }
              }}
            >
              Issue credential
            </Button>
          </div>
        </Panel>
        <div className="stack">
          <Panel title="Exact scope vocabulary">
            <KeyValueList
              items={SCOPES.map((scope) => ({
                term: scope,
                value: AUTOMATION_SCOPE_LABELS[scope] ?? scope,
              }))}
            />
            <p className="muted-block">
              Scopes are the API's fixed enum. Administrative scopes still require the
              account capability enforced by the server.
            </p>
          </Panel>
          <Notice tone="warning" title="Secret handling">
            After issue, the raw token is displayed once and removed from history state
            immediately. It is never written to browser storage or a URL.
          </Notice>
        </div>
      </div>
    </>
  );
}
