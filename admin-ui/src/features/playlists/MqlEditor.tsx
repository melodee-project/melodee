import { useId, useMemo, useRef, useState } from "react";
import type { ApiError } from "../../api/errors";
import { isAborted } from "../../api/errors";
import type { MqlField, MqlValidation } from "../../api/types";
import { Button } from "../../design-system/Button";
import { Notice } from "../../design-system/layout";
import { MQL_EXAMPLES, MQL_OPERATOR_HELP, diagnosticPosition } from "./dynamicPlaylist";

const SCOPE_LABEL: Record<string, string> = {
  catalog: "Catalog",
  current_listener: "Current listener",
  community: "Community",
};

const KIND_LABEL: Record<string, string> = {
  string: "text",
  int: "number",
  bool: "true/false",
};

function fieldHint(field: MqlField): string {
  const scope = field.scope ? (SCOPE_LABEL[field.scope] ?? field.scope) : "Catalog";
  const nullable = field.nullable ? ", nullable" : "";
  return `${scope} · ${KIND_LABEL[field.kind] ?? field.kind}${nullable}`;
}

/**
 * Labeled mql/1 source editor with a registry field picker, operator help and
 * positioned diagnostics. Server errors carry UTF-8 byte offsets; this editor
 * converts them to safe JavaScript string offsets before slicing or reporting a
 * line/column, so emoji, combining marks and non-Latin text are never split.
 */
export function MqlEditor({
  value,
  onChange,
  fields,
  fieldsLoading = false,
  fieldsError = null,
  onReloadFields,
  validation,
  validating = false,
  serverError = null,
  fieldError,
  disabled = false,
  onValidate,
}: {
  value: string;
  onChange: (value: string) => void;
  fields: ReadonlyArray<MqlField>;
  fieldsLoading?: boolean;
  fieldsError?: ApiError | null;
  onReloadFields?: () => void;
  validation: MqlValidation | null;
  validating?: boolean;
  serverError?: ApiError | null;
  fieldError?: string;
  disabled?: boolean;
  onValidate?: () => void;
}) {
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const fieldPickerId = useId();
  const helpId = useId();
  const diagnosticsId = useId();
  const [showHelp, setShowHelp] = useState(false);

  const fieldOptions = useMemo(
    () => [...fields].sort((left, right) => left.name.localeCompare(right.name)),
    [fields],
  );
  const scopeCounts = useMemo(() => {
    const counts = new Map<string, number>();
    for (const field of fields) {
      const scope = field.scope ?? "catalog";
      counts.set(scope, (counts.get(scope) ?? 0) + 1);
    }
    return counts;
  }, [fields]);
  const nullable = useMemo(
    () => fields.filter((field) => field.nullable).map((field) => field.name),
    [fields],
  );

  const insertField = (name: string) => {
    if (!name) return;
    const element = textareaRef.current;
    const selectionStart = element?.selectionStart ?? value.length;
    const selectionEnd = element?.selectionEnd ?? value.length;
    const next = `${value.slice(0, selectionStart)}${name}${value.slice(selectionEnd)}`;
    onChange(next);
    const caret = selectionStart + name.length;
    window.setTimeout(() => {
      const element = textareaRef.current;
      if (!element) return;
      element.focus();
      element.setSelectionRange(caret, caret);
    }, 0);
  };

  const diagnostics =
    validation && !validation.valid
      ? validation.errors.map((diagnostic, index) => {
          const position = diagnosticPosition(value, diagnostic.start, diagnostic.end);
          const snippet = value.slice(position.start, position.end);
          return { diagnostic, position, snippet, key: `${diagnostic.code}-${index}` };
        })
      : [];

  const describedBy = [
    helpId,
    diagnostics.length > 0 ? diagnosticsId : null,
    fieldError ? `${helpId}-error` : null,
  ]
    .filter(Boolean)
    .join(" ");

  return (
    <div className="field playlist-mql">
      <label htmlFor="playlist-mql-source">MQL source (mql/1)</label>
      <div className="chip-row" aria-label="MQL registry scopes">
        {["catalog", "current_listener", "community"].map((scope) => (
          <span key={scope} className="chip">
            {SCOPE_LABEL[scope]} · {scopeCounts.get(scope) ?? 0} fields
          </span>
        ))}
      </div>
      <div className="toolbar-inline">
        <label htmlFor={fieldPickerId} className="visually-hidden">
          Insert a registry field at the caret
        </label>
        <select
          id={fieldPickerId}
          value=""
          disabled={disabled || fieldsLoading || fieldOptions.length === 0}
          onChange={(event) => insertField(event.currentTarget.value)}
        >
          <option value="">
            {fieldsLoading
              ? "Loading registry fields…"
              : fields.length === 0
                ? "Registry fields unavailable"
                : "Insert registry field…"}
          </option>
          {fieldOptions.map((field) => (
            <option key={field.name} value={field.name}>
              {field.name} — {fieldHint(field)}
            </option>
          ))}
        </select>
        <Button compact onClick={() => setShowHelp((current) => !current)}>
          {showHelp ? "Hide operator help" : "Operator help"}
        </Button>
        {onValidate ? (
          <Button compact pending={validating} onClick={onValidate} disabled={disabled}>
            Validate
          </Button>
        ) : null}
      </div>
      <textarea
        id="playlist-mql-source"
        ref={textareaRef}
        className="mono-textarea"
        value={value}
        rows={7}
        spellCheck={false}
        autoCapitalize="off"
        autoCorrect="off"
        disabled={disabled}
        aria-required="true"
        aria-invalid={Boolean(fieldError) || diagnostics.length > 0 || undefined}
        aria-describedby={describedBy || undefined}
        onChange={(event) => onChange(event.currentTarget.value)}
      />
      <span id={helpId} className="field-help">
        A nonempty predicate only. The server parses and executes it; this page never
        evaluates MQL locally.{" "}
        {nullable.length > 0
          ? `Nullable fields: ${nullable.slice(0, 8).join(", ")}${nullable.length > 8 ? "…" : ""}. Missing values match only "is null".`
          : "Nullable semantics follow the server registry."}
      </span>
      {fieldError ? (
        <span id={`${helpId}-error`} className="field-error" role="alert">
          {fieldError}
        </span>
      ) : null}
      {fieldsError && !isAborted(fieldsError) ? (
        <Notice tone="warning" title="Registry fields unavailable">
          <p>
            The server field registry could not be loaded, so the picker is unavailable.
            Manual MQL entry and server validation still work.
          </p>
          {onReloadFields ? (
            <Button compact onClick={onReloadFields}>
              Retry registry
            </Button>
          ) : null}
        </Notice>
      ) : null}
      {showHelp ? (
        <div className="mql-help">
          <table>
            <caption>mql/1 operators</caption>
            <tbody>
              {MQL_OPERATOR_HELP.map((entry) => (
                <tr key={entry.syntax}>
                  <th scope="row">
                    <code>{entry.syntax}</code>
                  </th>
                  <td>{entry.meaning}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <p className="field-help">Examples:</p>
          <ul>
            {MQL_EXAMPLES.map((example) => (
              <li key={example}>
                <code>{example}</code>
              </li>
            ))}
          </ul>
        </div>
      ) : null}
      <div id={diagnosticsId} aria-live="polite" className="diagnostics">
        {validating ? <p role="status">Validating with the server…</p> : null}
        {serverError && !isAborted(serverError) ? (
          <p className="field-error" role="alert">
            {serverError.code === "invalid_mql"
              ? "The server rejected this predicate."
              : "Validation could not be completed."}{" "}
            {serverError.requestId ? `Request ${serverError.requestId}.` : ""}
          </p>
        ) : null}
        {validation?.valid ? (
          <p className="field-ok">
            Valid mql/1
            {typeof validation.nodeCount === "number"
              ? ` · ${validation.nodeCount} nodes`
              : ""}
            . Saving validates again on the server.
          </p>
        ) : null}
        {diagnostics.length > 0 ? (
          <ul className="diagnostic-list">
            {diagnostics.map(({ diagnostic, position, snippet, key }) => (
              <li key={key}>
                <strong>{diagnostic.code}</strong> at line {position.line}, column{" "}
                {position.column}: {diagnostic.message}
                {snippet ? (
                  <>
                    {" "}
                    near <code>{snippet}</code>
                  </>
                ) : null}
              </li>
            ))}
          </ul>
        ) : null}
      </div>
    </div>
  );
}
