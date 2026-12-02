import { useEffect, useState } from "react";
import { IconCheck, IconCopy, IconKey, IconX } from "@tabler/icons-react";
import { Button } from "./Button";
import { useToast } from "./Toast";
import { Notice } from "./layout";

export function CopyControl({
  value,
  label = "Copy",
  compact = false,
}: {
  value: string;
  label?: string;
  compact?: boolean;
}) {
  const { notify } = useToast();
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), 2000);
    return () => window.clearTimeout(timer);
  }, [copied]);

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(value);
      setCopied(true);
      notify({ tone: "success", title: "Copied to clipboard" });
    } catch {
      notify({
        tone: "warning",
        title: "The clipboard was not available",
        message: "Select the value and copy it manually.",
      });
    }
  };

  return (
    <Button
      compact={compact}
      icon={copied ? <IconCheck size={14} /> : <IconCopy size={14} />}
      onClick={copy}
      aria-label={label}
    >
      {compact ? undefined : copied ? "Copied" : label}
    </Button>
  );
}

/**
 * One-time secret disclosure. The value lives only in caller memory; this
 * component never writes it to storage, a URL or analytics. Dismissal is explicit
 * and permanent for the current view.
 */
export function SecretReveal({
  title,
  value,
  hint,
  onDismiss,
}: {
  title: string;
  value: string;
  hint?: string;
  onDismiss: () => void;
}) {
  return (
    <Notice
      tone="warning"
      icon={<IconKey size={18} />}
      title={title}
      actions={
        <>
          <CopyControl value={value} label="Copy secret" />
          <Button icon={<IconX size={14} />} onClick={onDismiss}>
            I have saved it — close
          </Button>
        </>
      }
    >
      <p>
        This value is displayed once and cannot be retrieved again. Copy it now and
        store it in the intended secret manager.
      </p>
      <div className="secret-value" data-testid="one-time-secret">
        {value}
      </div>
      {hint ? <p>{hint}</p> : null}
      <p>
        It is not written to browser storage, a URL, logs or analytics. Closing this
        view removes it from application state.
      </p>
    </Notice>
  );
}

export function JsonPreview({
  value,
  title = "Response payload",
  maxChars = 40_000,
}: {
  value: unknown;
  title?: string;
  maxChars?: number;
}) {
  let text: string;
  try {
    text = JSON.stringify(value, null, 2) ?? "null";
  } catch {
    text = "The payload could not be serialized.";
  }
  const truncated = text.length > maxChars;
  return (
    <div>
      <div className="section-head">
        <h3>{title}</h3>
        {truncated ? (
          <span className="hint">
            Truncated at {maxChars.toLocaleString()} characters
          </span>
        ) : null}
      </div>
      <pre className="json-panel" tabIndex={0} aria-label={title}>
        {truncated ? `${text.slice(0, maxChars)}\n…` : text}
      </pre>
    </div>
  );
}
