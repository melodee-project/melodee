import { useState, type ReactNode } from "react";
import { Modal, TextInput } from "@mantine/core";
import { IconAlertTriangle } from "@tabler/icons-react";
import type { ApiError } from "../api/errors";
import {
  describeApiError,
  isConflict,
  isOutcomeUnknown,
  isReauthenticationRequired,
} from "../api/errors";
import { Button } from "./Button";
import { Notice } from "./layout";

export type ConfirmDialogProps = {
  opened: boolean;
  title: string;
  intro?: string;
  entity?: { label: string; value: string; detail?: string };
  consequence?: string;
  confirmLabel: string;
  destructive?: boolean;
  requireReason?: boolean;
  requirePhrase?: string;
  pending?: boolean;
  error?: ApiError | null;
  onCancel: () => void;
  onConfirm: (input: { reason: string }) => void;
  onResolveConflict?: () => void;
  /** Hand off to the Auth UI for a recent-auth step-up. */
  onReauthenticate?: () => void;
  children?: ReactNode;
};

/**
 * Explicit confirmation for a consequential mutation. Cancel is on the left and
 * the committing action on the right; destructive actions require a typed phrase
 * when requested. The typed phrase is UI-only unless the request schema defines
 * it. Focus starts on Cancel and is restored by the Modal on close.
 */
export function ConfirmDialog({
  opened,
  title,
  intro,
  entity,
  consequence,
  confirmLabel,
  destructive = false,
  requireReason = false,
  requirePhrase,
  pending = false,
  error,
  onCancel,
  onConfirm,
  onResolveConflict,
  onReauthenticate,
  children,
}: ConfirmDialogProps) {
  const [reason, setReason] = useState("");
  const [phrase, setPhrase] = useState("");
  const [attempted, setAttempted] = useState(false);

  const [wasOpened, setWasOpened] = useState(opened);
  if (wasOpened !== opened) {
    setWasOpened(opened);
    if (opened) {
      setReason("");
      setPhrase("");
      setAttempted(false);
    }
  }

  const reasonInvalid = requireReason && reason.trim().length < 3;
  const phraseInvalid = Boolean(requirePhrase) && phrase !== requirePhrase;
  const reauthenticationRequired = isReauthenticationRequired(error);
  const described = reauthenticationRequired
    ? {
        title: "Confirm your identity to continue",
        detail:
          "This is a sensitive action and the server requires a recent sign-in. " +
          "Confirm with a passkey or an email link in the Melodee Auth UI, then " +
          "return to this page. Nothing was changed.",
      }
    : describeApiError(error);

  return (
    <Modal
      opened={opened}
      onClose={pending ? () => undefined : onCancel}
      title={<span className="dialog-title">{title}</span>}
      size="lg"
      closeOnClickOutside={!pending}
      closeOnEscape={!pending}
      withCloseButton={!pending}
      closeButtonProps={{ "aria-label": "Close dialog" }}
    >
      <div className="dialog-intro">{intro}</div>
      {entity ? (
        <div className="dialog-entity">
          <strong>{entity.label}</strong>
          <span className="mono-block">{entity.value}</span>
          {entity.detail ? <div className="muted-block">{entity.detail}</div> : null}
        </div>
      ) : null}
      {consequence ? (
        <p className={destructive ? "dialog-consequence" : "muted-block"}>
          {consequence}
        </p>
      ) : null}
      {children}

      {requireReason ? (
        <div className="field">
          <label htmlFor="confirm-reason">
            Reason{" "}
            <span className="field-required" aria-hidden="true">
              *
            </span>
          </label>
          <textarea
            id="confirm-reason"
            value={reason}
            onChange={(event) => setReason(event.target.value)}
            maxLength={500}
            aria-required="true"
            aria-invalid={attempted && reasonInvalid ? true : undefined}
            aria-describedby="confirm-reason-help"
            placeholder="Explain why this action is being taken"
          />
          <small id="confirm-reason-help">
            Recorded in the server audit event. Required; 3–500 characters.
          </small>
          {attempted && reasonInvalid ? (
            <span className="field-error" role="alert">
              Enter a reason of at least 3 characters.
            </span>
          ) : null}
        </div>
      ) : null}

      {requirePhrase ? (
        <div className="field">
          <label htmlFor="confirm-phrase">
            Type{" "}
            <span className="mono-block" style={{ display: "inline" }}>
              {requirePhrase}
            </span>{" "}
            to confirm
          </label>
          <TextInput
            id="confirm-phrase"
            value={phrase}
            onChange={(event) => setPhrase(event.currentTarget.value)}
            autoComplete="off"
            spellCheck={false}
            aria-required="true"
            aria-invalid={attempted && phraseInvalid ? true : undefined}
          />
          <small>
            This phrase is checked on this screen only. The server independently checks
            the request.
          </small>
        </div>
      ) : null}

      {error ? (
        <Notice
          tone={isConflict(error) ? "warning" : "danger"}
          icon={<IconAlertTriangle size={16} />}
          title={described.title}
        >
          <p>{described.detail}</p>
          {isOutcomeUnknown(error) ? (
            <p>
              The request may or may not have been accepted. Re-read the record before
              retrying; do not resubmit blindly.
            </p>
          ) : null}
          {error.requestId ? (
            <div className="error-details">Request id: {error.requestId}</div>
          ) : null}
          {reauthenticationRequired && onReauthenticate ? (
            <div className="button-row" style={{ marginTop: 8 }}>
              <Button onClick={onReauthenticate}>Confirm it&apos;s you</Button>
            </div>
          ) : isConflict(error) && onResolveConflict ? (
            <div className="button-row" style={{ marginTop: 8 }}>
              <Button onClick={onResolveConflict}>Re-read current values</Button>
            </div>
          ) : null}
        </Notice>
      ) : null}

      <div className="dialog-actions">
        <Button onClick={onCancel} disabled={pending} data-autofocus>
          Cancel
        </Button>
        <Button
          variant={destructive ? "danger" : "primary"}
          pending={pending}
          onClick={() => {
            setAttempted(true);
            if (reasonInvalid || phraseInvalid) return;
            onConfirm({ reason: reason.trim() });
          }}
        >
          {confirmLabel}
        </Button>
      </div>
    </Modal>
  );
}
