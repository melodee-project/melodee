import { useState } from "react";
import { IconKey, IconRefresh } from "@tabler/icons-react";
import { reissueAccountInvitation } from "../../api/endpoints";
import type { AdminAccount, AdminInvitationCreated } from "../../api/types";
import { useMutation } from "../../shared/useMutation";
import { useToast } from "../../design-system/Toast";
import { Panel, Notice, KeyValueList } from "../../design-system/layout";
import { MutationError } from "../../design-system/AsyncBoundary";
import { Button } from "../../design-system/Button";
import { formatDateTime } from "../../shared/format";
import { adminContinuation } from "../../shared/return-to";
import { authReauthUrl } from "../../app/auth-ui";

/**
 * Replacement enrollment invitation for an account that was provisioned but
 * never enrolled a sign-in method.
 *
 * The panel offers the action only when the server-reported account state looks
 * eligible, and never assumes it is authoritative: an account that already has a
 * verified sign-in path answers `409 sign_in_path_exists`, which is shown as a
 * conflict instead of being silently retried. The one-time token is rendered
 * once from the response and is not stored anywhere client-side.
 */
export function SignInInvitationPanel({
  account,
  disabledReason,
  onChanged,
}: {
  account: AdminAccount;
  disabledReason?: string;
  onChanged: () => void;
}) {
  const { notify } = useToast();
  const [issued, setIssued] = useState<AdminInvitationCreated | null>(null);
  const reissue = useMutation((expiresInHours?: number) =>
    reissueAccountInvitation(account.id, expiresInHours ? { expiresInHours } : {}),
  );

  const active = account.status === "active";
  const neverEnrolled = account.verifiedContacts === 0 && account.passkeys === 0;
  const eligible = active && neverEnrolled && !disabledReason;

  const conflict = reissue.error?.code === "sign_in_path_exists";

  const issue = async () => {
    setIssued(null);
    const result = await reissue.run(undefined);
    if (result) {
      setIssued(result);
      notify({
        tone: "success",
        title: "Invitation issued",
        message: "Deliver the one-time token out of band. It is not shown again.",
      });
      onChanged();
    }
  };

  return (
    <Panel title="Sign-in invitation" icon={<IconKey size={17} />}>
      {disabledReason ? (
        <p className="muted-block">{disabledReason}</p>
      ) : !active ? (
        <p className="muted-block">
          The account is disabled. Enable it before issuing an invitation; the server
          refuses an invitation for an inactive account.
        </p>
      ) : !neverEnrolled ? (
        <p className="muted-block">
          This account already has a verified contact or passkey, so it can sign in
          without an invitation and the server refuses one. The owner recovers access
          through the Auth UI recovery flow, not through an administrative enrollment
          token.
        </p>
      ) : (
        <p className="muted-block">
          This account was provisioned but never enrolled a sign-in method. Issuing an
          invitation replaces any pending or lost token and returns a new one-time token
          exactly once. The account, its profile and its capability grants are
          unchanged.
        </p>
      )}

      {eligible ? (
        <div className="button-row">
          <Button
            icon={<IconKey size={15} />}
            pending={reissue.pending}
            onClick={() => void issue()}
          >
            Send sign-in invitation
          </Button>
        </div>
      ) : null}

      {conflict ? (
        <Notice tone="warning" title="This account already has a sign-in path">
          The server refused the invitation because the account already holds a verified
          contact, a passkey or a linked identity, so an administrative enrollment token
          is not allowed. Re-read the account before deciding; the owner should use
          their existing method or the Auth UI recovery flow.
          <div className="button-row" style={{ marginTop: 8 }}>
            <Button icon={<IconRefresh size={14} />} onClick={onChanged}>
              Re-read the account
            </Button>
          </div>
        </Notice>
      ) : (
        <MutationError
          error={reissue.error}
          onReRead={onChanged}
          onReauthenticate={() => {
            window.location.assign(
              authReauthUrl(adminContinuation(`/access/accounts/${account.id}`)),
            );
          }}
        />
      )}

      {issued ? (
        <Notice tone="warning" title="One-time enrollment token — shown once">
          <p>
            Give this link to the recipient through a trusted channel. It is not stored
            in plain text and cannot be retrieved again.
          </p>
          <KeyValueList
            items={[
              {
                term: "Invitation link",
                value: <span className="mono-block">{issued.enrollmentPath}</span>,
              },
              {
                term: "Token",
                value: <span className="mono-block">{issued.enrollmentToken}</span>,
              },
              {
                term: "Expires",
                value: formatDateTime(issued.expiresAtMillis),
              },
            ]}
          />
          <p className="muted-block">
            The recipient opens the link, accepts the invitation, then adds a passkey or
            verifies an email address before signing out.
          </p>
        </Notice>
      ) : null}
    </Panel>
  );
}
