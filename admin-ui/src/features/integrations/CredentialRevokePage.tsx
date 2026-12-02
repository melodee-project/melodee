import { useState } from "react";
import { useNavigate, useParams, useSearchParams } from "react-router";
import { IconAlertTriangle, IconKey } from "@tabler/icons-react";
import {
  listAutomationTokens,
  listCompatibilityCredentials,
  revokeAutomationToken,
  revokeCompatibilityCredential,
} from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import { PageHeader, Panel, Notice, KeyValueList } from "../../design-system/layout";
import { MutationError } from "../../design-system/AsyncBoundary";
import { LinkButton } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import { formatDateTime } from "../../shared/format";

export function CredentialRevokePage() {
  const { credentialId = "" } = useParams();
  const [, setParams] = useSearchParams();
  usePageTitle("Revoke credential");
  const navigate = useNavigate();
  const { notify } = useToast();
  const tokens = useApiResource(
    (signal) => listAutomationTokens(signal),
    "revoke-tokens",
  );
  const compatibility = useApiResource(
    (signal) => listCompatibilityCredentials(null, signal),
    "revoke-compatibility",
  );
  const token = tokens.data?.find((item) => item.id === credentialId) ?? null;
  const compat = compatibility.data?.find((item) => item.id === credentialId) ?? null;
  const [open, setOpen] = useState(true);
  const revokeToken = useMutation((id: string) => revokeAutomationToken(id));
  const revokeCompat = useMutation((id: string) => revokeCompatibilityCredential(id));
  const loading = tokens.status === "loading" || compatibility.status === "loading";
  const found = token !== null || compat !== null;

  const close = () => {
    setOpen(false);
    revokeToken.reset();
    revokeCompat.reset();
    setParams(new URLSearchParams(), { replace: true });
  };

  return (
    <>
      <PageHeader
        title="Revoke credential"
        eyebrow="Credential lifecycle"
        description={<span className="mono">{credentialId}</span>}
        actions={
          <LinkButton to="/integrations/automation">Automation credentials</LinkButton>
        }
      />
      {loading ? (
        <Panel title="Locating credential">
          <div className="skeleton" style={{ width: "50%" }} />
        </Panel>
      ) : !found ? (
        <>
          <Notice
            tone="warning"
            icon={<IconAlertTriangle size={16} />}
            title="Credential not found"
          >
            The pinned API publishes no credential GET operation. This page locates the
            credential in the caller-owned automation and compatibility inventories. No
            matching credential was returned.
          </Notice>
          <LinkButton to="/integrations/automation">
            Back to automation credentials
          </LinkButton>
        </>
      ) : (
        <>
          <Panel title="Credential" icon={<IconKey size={17} />}>
            <KeyValueList
              items={
                token
                  ? [
                      { term: "Type", value: "Automation token" },
                      { term: "Name", value: token.name },
                      { term: "Purpose", value: token.purpose },
                      { term: "Scopes", value: token.scopes.join(", ") },
                      { term: "Expires", value: formatDateTime(token.expiresAtMillis) },
                      { term: "State", value: token.revoked ? "Revoked" : "Active" },
                    ]
                  : [
                      { term: "Type", value: "Compatibility credential" },
                      { term: "Protocol", value: compat?.protocol ?? "" },
                      { term: "Label", value: compat?.label ?? "" },
                      {
                        term: "Created",
                        value: compat ? formatDateTime(compat.createdAtMillis) : "",
                      },
                      { term: "State", value: compat?.revoked ? "Revoked" : "Active" },
                    ]
              }
            />
          </Panel>
          {revokeToken.error ? <MutationError error={revokeToken.error} /> : null}
          {revokeCompat.error ? <MutationError error={revokeCompat.error} /> : null}
        </>
      )}

      <ConfirmDialog
        opened={open && found}
        title="Revoke this credential"
        intro="Revoke the selected caller-owned credential using its exact type-specific endpoint. The API body is empty; no extra fields are invented."
        entity={{
          label: token ? "Automation token" : "Compatibility credential",
          value: credentialId,
          detail: token
            ? `${token.name} · ${token.purpose}`
            : compat
              ? `${compat.protocol} · ${compat.label}`
              : undefined,
        }}
        requirePhrase="REVOKE"
        confirmLabel="Revoke credential"
        destructive
        pending={token ? revokeToken.pending : revokeCompat.pending}
        error={token ? revokeToken.error : revokeCompat.error}
        onCancel={() => {
          close();
          navigate(token ? "/integrations/automation" : "/access/compatibility");
        }}
        onConfirm={async () => {
          if (!token && !compat) return;
          const result = token
            ? await revokeToken.run(credentialId)
            : await revokeCompat.run(credentialId);
          if (result !== null) {
            notify({ tone: "success", title: "Credential revoked" });
            close();
            navigate(token ? "/integrations/automation" : "/access/compatibility");
          }
        }}
        onResolveConflict={() => {
          tokens.reload();
          compatibility.reload();
        }}
      />
    </>
  );
}
