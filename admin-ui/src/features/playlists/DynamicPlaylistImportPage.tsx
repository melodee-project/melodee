import { useEffect, useMemo, useRef, useState } from "react";
import { useNavigate, useSearchParams } from "react-router";
import { IconArrowLeft, IconFileImport, IconUpload } from "@tabler/icons-react";
import { ApiError, isAborted } from "../../api/errors";
import {
  adminApplyDynamicPlaylistImport,
  adminPreviewDynamicPlaylistImport,
  applyDynamicPlaylistImport,
  previewDynamicPlaylistImport,
} from "../../api/endpoints";
import type { DefinitionImportMode, DefinitionImportPreview } from "../../api/types";
import { usePageTitle } from "../../shared/usePageTitle";
import { formatDateTime } from "../../shared/format";
import { PageHeader, Panel, Notice, KeyValueList } from "../../design-system/layout";
import { Button, LinkButton } from "../../design-system/Button";
import { MutationError } from "../../design-system/AsyncBoundary";
import {
  MAX_IMPORT_BYTES,
  RESULT_ORDER_LABEL,
  detectSnapshot,
  displayBasename,
  parseImportText,
  utf8ByteLength,
  type PlaylistScope,
} from "./dynamicPlaylist";

function newIdempotencyKey(): string {
  const cryptoApi = globalThis.crypto;
  if (cryptoApi && typeof cryptoApi.randomUUID === "function") {
    return cryptoApi.randomUUID();
  }
  return `import-${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
}

function readString(
  source: Record<string, unknown> | null | undefined,
  key: string,
): string | null {
  if (!source) return null;
  const value = source[key];
  return typeof value === "string" ? value : null;
}

function readPolicy(source: Record<string, unknown> | null | undefined): string {
  if (!source) return "—";
  const policy = source.resultPolicy;
  if (typeof policy !== "object" || policy === null) return "Legacy / absent";
  const record = policy as Record<string, unknown>;
  const order = typeof record.order === "string" ? record.order : "";
  const maxTracks = typeof record.maxTracks === "number" ? record.maxTracks : null;
  return `${RESULT_ORDER_LABEL[order as keyof typeof RESULT_ORDER_LABEL] ?? order} · ${
    maxTracks === null ? "no cap" : `${maxTracks} Tracks`
  }`;
}

function acknowledgementHelp(code: string): string {
  switch (code) {
    case "community_population":
      return "I understand that community membership uses only opted-in active accounts and changes with consent.";
    case "legacy_conversion":
      return "I reviewed the legacy-to-native conversion and accept the shown differences.";
    case "source_override":
      return "I confirm the explicit source namespace/instance; it does not grant ownership or authority.";
    case "replace_existing":
      return "I reviewed the current definition revision and intend to replace it.";
    default:
      return `I acknowledge ${code.replaceAll("_", " ")}.`;
  }
}

export function DynamicPlaylistImportPage() {
  usePageTitle("Import Dynamic Playlist");
  const [searchParams, setSearchParams] = useSearchParams();
  const navigate = useNavigate();
  const scope: PlaylistScope =
    searchParams.get("scope") === "personal" ? "personal" : "catalog";
  const [text, setText] = useState("");
  const [fileName, setFileName] = useState<string | null>(null);
  const [mode, setMode] = useState<DefinitionImportMode>("create");
  const [sourceNamespace, setSourceNamespace] = useState("legacy-csharp");
  const [sourceInstance, setSourceInstance] = useState("admin-ui-import");
  const [preview, setPreview] = useState<DefinitionImportPreview | null>(null);
  const [previewing, setPreviewing] = useState(false);
  const [previewError, setPreviewError] = useState<ApiError | null>(null);
  const [applyPending, setApplyPending] = useState(false);
  const [applyError, setApplyError] = useState<ApiError | null>(null);
  const [acknowledged, setAcknowledged] = useState<Set<string>>(new Set());
  const [now, setNow] = useState(() => Date.now());
  const [replaceTarget, setReplaceTarget] = useState<{
    id: string;
    revision: number;
  } | null>(null);
  const applyKey = useRef<string | null>(null);
  const controller = useRef<AbortController | null>(null);

  const parsed = useMemo(() => parseImportText(text), [text]);
  const document = parsed.ok ? parsed.document : null;
  const snapshot = document ? detectSnapshot(document) : null;
  const byteCount = utf8ByteLength(text);
  // A native document carries its own source. Legacy C# configuration and the
  // draft wrapper omit it, so the operator must name the historical source
  // namespace/instance explicitly; the server never infers ownership from it.
  const isLegacyDocument = Boolean(document) && !readString(document, "schema");
  const sourceOverrideInvalid =
    isLegacyDocument &&
    (sourceNamespace.trim().length === 0 ||
      sourceNamespace.trim().length > 200 ||
      sourceInstance.trim().length === 0 ||
      sourceInstance.trim().length > 200);

  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 10_000);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    return () => controller.current?.abort();
  }, []);

  const invalidatePlan = () => {
    controller.current?.abort();
    setPreview(null);
    setPreviewError(null);
    setReplaceTarget(null);
    setAcknowledged(new Set());
    applyKey.current = null;
  };

  const updateText = (value: string, name: string | null) => {
    setText(value);
    setFileName(name);
    setApplyError(null);
    invalidatePlan();
  };

  const onFile = async (file: File | undefined) => {
    if (!file) return;
    setApplyError(null);
    setPreviewError(null);
    if (file.size > MAX_IMPORT_BYTES) {
      invalidatePlan();
      setText("");
      setFileName(displayBasename(file.name));
      setPreviewError(
        new ApiError({
          kind: "contract",
          status: 0,
          code: "import_too_large",
        }),
      );
      return;
    }
    const content = await file.text();
    updateText(content, displayBasename(file.name));
  };

  const changeMode = (
    next: DefinitionImportMode,
    target?: { id: string; revision: number },
  ) => {
    setMode(next);
    setApplyError(null);
    invalidatePlan();
    setReplaceTarget(next === "replace" && target ? target : null);
  };

  const requestPreview = async () => {
    if (!parsed.ok || snapshot?.isSnapshot) return;
    setPreviewing(true);
    setPreviewError(null);
    setApplyError(null);
    controller.current?.abort();
    const pending = new AbortController();
    controller.current = pending;
    try {
      const body: Parameters<typeof previewDynamicPlaylistImport>[0] = {
        document: parsed.document,
        mode,
        ...(isLegacyDocument
          ? {
              sourceOverride: {
                namespace: sourceNamespace.trim(),
                instance: sourceInstance.trim(),
              },
            }
          : {}),
        ...(mode === "replace" && replaceTarget
          ? {
              targetPlaylistId: replaceTarget.id,
              revision: replaceTarget.revision,
            }
          : {}),
      };
      const value =
        scope === "catalog"
          ? await adminPreviewDynamicPlaylistImport(body, pending.signal)
          : await previewDynamicPlaylistImport(body, pending.signal);
      if (pending.signal.aborted) return;
      setPreview(value);
      setAcknowledged(new Set());
      applyKey.current = newIdempotencyKey();
    } catch (caught) {
      if (isAborted(caught)) return;
      setPreviewError(
        caught instanceof ApiError
          ? caught
          : new ApiError({ kind: "contract", status: 0, code: "unexpected_error" }),
      );
    } finally {
      if (!pending.signal.aborted) setPreviewing(false);
    }
  };

  const planExpired =
    preview?.expiresAtMillis !== null &&
    preview?.expiresAtMillis !== undefined &&
    preview.expiresAtMillis <= now;
  const requiredAcknowledgements = preview?.requiredAcknowledgements ?? [];
  const allAcknowledged = requiredAcknowledgements.every((code) =>
    acknowledged.has(code),
  );
  const canApply =
    Boolean(preview) &&
    preview?.canApply === true &&
    Boolean(preview.planId) &&
    !planExpired &&
    allAcknowledged &&
    !snapshot?.isSnapshot;

  const apply = async () => {
    if (!preview?.planId || !canApply || applyPending) return;
    const key = applyKey.current ?? newIdempotencyKey();
    applyKey.current = key;
    setApplyPending(true);
    setApplyError(null);
    try {
      const acknowledgements = [...acknowledged].sort();
      const result =
        scope === "catalog"
          ? await adminApplyDynamicPlaylistImport(preview.planId, acknowledgements, key)
          : await applyDynamicPlaylistImport(preview.planId, acknowledgements, key);
      navigate(`/library/playlists/${result.playlistId}`);
    } catch (caught) {
      if (isAborted(caught)) return;
      const apiError =
        caught instanceof ApiError
          ? caught
          : new ApiError({ kind: "contract", status: 0, code: "unexpected_error" });
      setApplyError(apiError);
      if (apiError.status === 410 || apiError.status === 409) {
        // Keep the input and the stable display; require a fresh preview.
        setPreview(null);
        setReplaceTarget(null);
        setAcknowledged(new Set());
        applyKey.current = null;
      }
    } finally {
      setApplyPending(false);
    }
  };

  const setScope = (next: PlaylistScope) => {
    const params = new URLSearchParams(searchParams);
    params.set("scope", next);
    setSearchParams(params, { replace: true });
    setMode("create");
    setReplaceTarget(null);
    invalidatePlan();
  };

  return (
    <div className="stack">
      <PageHeader
        eyebrow="Library · Dynamic Playlists"
        title="Import definition JSON"
        description="Preview validation, conversions, warnings and destination scope before an explicit apply. An invalid document never creates or rewrites a definition."
        actions={
          <LinkButton to="/library/playlists" icon={<IconArrowLeft size={14} />}>
            Cancel and return
          </LinkButton>
        }
      />

      <div className="split">
        <div className="stack">
          <Panel title="1 · Source document" id="import-source">
            <div className="field">
              <label htmlFor="import-scope">Destination scope</label>
              <select
                id="import-scope"
                value={scope}
                onChange={(event) =>
                  setScope(event.currentTarget.value as PlaylistScope)
                }
              >
                <option value="catalog">
                  Catalog template — requires catalog administration
                </option>
                <option value="personal">My personal definition</option>
              </select>
              <small>
                The plan and its apply endpoint are bound to this scope. Changing it
                discards the current review.
              </small>
            </div>

            <div className="field">
              <label htmlFor="import-file">Definition file (.json)</label>
              <input
                id="import-file"
                type="file"
                accept=".json,.bak,application/json"
                onChange={(event) => void onFile(event.currentTarget.files?.[0])}
              />
              <small>
                Maximum 256 KiB. Native `melodee-dynamic-playlist/1`, draft-wrapper and
                legacy C# JSON are accepted, including `.json.legacy-csharp.bak`
                backups; the server validates contents.
                {fileName ? ` Selected: ${fileName}.` : ""}
              </small>
            </div>

            {isLegacyDocument ? (
              <div className="form-grid">
                <div className="field">
                  <label htmlFor="import-source-namespace">
                    Legacy source namespace
                  </label>
                  <input
                    id="import-source-namespace"
                    value={sourceNamespace}
                    maxLength={200}
                    onChange={(event) => {
                      setSourceNamespace(event.currentTarget.value);
                      invalidatePlan();
                    }}
                    aria-invalid={sourceNamespace.trim().length === 0 || undefined}
                  />
                </div>
                <div className="field">
                  <label htmlFor="import-source-instance">Legacy source instance</label>
                  <input
                    id="import-source-instance"
                    value={sourceInstance}
                    maxLength={200}
                    onChange={(event) => {
                      setSourceInstance(event.currentTarget.value);
                      invalidatePlan();
                    }}
                    aria-invalid={sourceInstance.trim().length === 0 || undefined}
                  />
                </div>
                <small>
                  Legacy C# files and draft wrappers omit source identity. Name the
                  historical namespace and installation instance so repeated imports
                  reconcile to the same definition. This never grants ownership,
                  management scope or consent.
                </small>
              </div>
            ) : null}

            <div className="field">
              <label htmlFor="import-paste">Or paste UTF-8 JSON</label>
              <textarea
                id="import-paste"
                className="mono-textarea"
                rows={10}
                value={text}
                spellCheck={false}
                onChange={(event) => updateText(event.currentTarget.value, fileName)}
                aria-describedby="import-size"
                aria-invalid={
                  (!parsed.ok && text.length > 0) || byteCount > MAX_IMPORT_BYTES
                    ? true
                    : undefined
                }
              />
              <small id="import-size">
                {byteCount.toLocaleString()} of {MAX_IMPORT_BYTES.toLocaleString()}{" "}
                bytes (UTF-8). Any edit invalidates the current preview plan.
              </small>
            </div>

            {!parsed.ok && text.length > 0 ? (
              <Notice tone="danger" title="Document not accepted">
                <p>{parsed.error}</p>
              </Notice>
            ) : null}
            {snapshot?.isSnapshot ? (
              <Notice tone="warning" title="This is a static playlist snapshot">
                <p>{snapshot.explanation}</p>
                <p>
                  Use the documented CLI snapshot import command instead. This screen
                  will not create a dynamic definition from captured Tracks.
                </p>
              </Notice>
            ) : null}
            {parsed.ok && !snapshot?.isSnapshot ? (
              <p className="muted-block">
                JSON object parsed locally. The server remains the schema, conversion
                and semantic authority; this page performs no SQL conversion.
              </p>
            ) : null}
          </Panel>

          <Panel title="2 · Review and apply" id="import-review">
            <div className="field">
              <label htmlFor="import-mode">Apply decision</label>
              <select
                id="import-mode"
                value={mode}
                onChange={(event) =>
                  changeMode(event.currentTarget.value as DefinitionImportMode)
                }
              >
                <option value="create">Create a new definition</option>
                <option value="copy">Import as a copy (new identity)</option>
                <option value="replace">Replace the reviewed definition</option>
              </select>
              <small>
                Replace requires the target identity and revision from a conflict
                review. Copy never takes a source mapping.
              </small>
            </div>

            {mode === "replace" && !replaceTarget ? (
              <Notice tone="warning" title="Replace target missing">
                <p>
                  A replace plan needs the reviewed target and revision. Use the
                  conflict actions in the preview first.
                </p>
              </Notice>
            ) : null}
            {replaceTarget ? (
              <p className="muted-block">
                Replace target <span className="mono-block">{replaceTarget.id}</span> at
                reviewed revision {replaceTarget.revision}.
              </p>
            ) : null}

            <div className="button-row">
              <Button
                variant="primary"
                icon={<IconFileImport size={14} />}
                pending={previewing}
                disabled={
                  !parsed.ok ||
                  Boolean(snapshot?.isSnapshot) ||
                  sourceOverrideInvalid ||
                  (mode === "replace" && !replaceTarget)
                }
                onClick={() => void requestPreview()}
              >
                {preview ? "Re-preview plan" : "Preview plan"}
              </Button>
              {planExpired ? (
                <Button
                  icon={<IconUpload size={14} />}
                  onClick={() => void requestPreview()}
                >
                  Re-preview expired plan
                </Button>
              ) : null}
            </div>

            {sourceOverrideInvalid ? (
              <Notice tone="danger" title="Legacy source identity required">
                <p>
                  Enter a namespace and instance of 1–200 characters before previewing
                  this legacy document.
                </p>
              </Notice>
            ) : null}
            {previewError ? <MutationError error={previewError} /> : null}
            {applyError ? <MutationError error={applyError} /> : null}

            {preview ? (
              <>
                <div className="chips">
                  <span className="chip">Decision: {preview.decision}</span>
                  <span className="chip">
                    Can apply: {preview.canApply ? "yes" : "no"}
                  </span>
                  <span className="chip">
                    Plan expires:{" "}
                    {preview.expiresAtMillis
                      ? formatDateTime(preview.expiresAtMillis)
                      : "no expiry reported"}
                  </span>
                  {planExpired ? <span className="chip">Expired</span> : null}
                </div>

                <KeyValueList
                  items={[
                    {
                      term: "Source format",
                      value:
                        readString(document, "schema") ??
                        (typeof document?.schemaVersion === "number" ||
                        typeof document?.schemaVersion === "string"
                          ? `schemaVersion ${String(document.schemaVersion)}`
                          : "Server-detected"),
                    },
                    {
                      term: "Source",
                      value: preview.source ? (
                        <span className="mono-block">
                          {preview.source.namespace} / {preview.source.instance} /{" "}
                          {preview.source.id}
                        </span>
                      ) : (
                        "No source identity"
                      ),
                    },
                    { term: "Decision", value: preview.decision },
                    {
                      term: "Target",
                      value: preview.targetPlaylistId ? (
                        <span className="mono-block">
                          {preview.targetPlaylistId} · revision{" "}
                          {preview.targetRevision ?? "—"}
                        </span>
                      ) : (
                        "New definition"
                      ),
                    },
                    {
                      term: "Proposed policy",
                      value: readPolicy(preview.normalizedDefinition),
                    },
                    {
                      term: "Proposed scope",
                      value: scope === "catalog" ? "Catalog template" : "Personal",
                    },
                  ]}
                />

                {preview.normalizedDefinition ? (
                  <div className="stack-sm">
                    <h3 className="section-title">Converted definition</h3>
                    <KeyValueList
                      items={[
                        {
                          term: "Title",
                          value:
                            readString(preview.normalizedDefinition, "title") ?? "—",
                        },
                        {
                          term: "Description",
                          value:
                            readString(preview.normalizedDefinition, "description") ??
                            "—",
                        },
                        {
                          term: "Visibility",
                          value:
                            readString(preview.normalizedDefinition, "visibility") ??
                            "—",
                        },
                        {
                          term: "Active",
                          value:
                            preview.normalizedDefinition.isActive === true
                              ? "Active"
                              : "Inactive",
                        },
                        {
                          term: "MQL version",
                          value:
                            readString(preview.normalizedDefinition, "mqlVersion") ??
                            "mql/1",
                        },
                        {
                          term: "MQL source",
                          value: (
                            <span className="mono-block">
                              {readString(preview.normalizedDefinition, "mqlQuery") ??
                                "—"}
                            </span>
                          ),
                        },
                      ]}
                    />
                  </div>
                ) : null}

                {preview.differences.length > 0 ? (
                  <Notice tone="info" title="Proposed changes">
                    <ul>
                      {preview.differences.map((difference) => (
                        <li key={difference}>{difference}</li>
                      ))}
                    </ul>
                  </Notice>
                ) : null}
                {preview.warnings.length > 0 ? (
                  <Notice tone="warning" title="Warnings">
                    <ul>
                      {preview.warnings.map((warning) => (
                        <li key={warning}>{warning}</li>
                      ))}
                    </ul>
                  </Notice>
                ) : null}
                {preview.errors.length > 0 ? (
                  <Notice tone="danger" title="Unsupported or invalid fields">
                    <ul>
                      {preview.errors.map((error) => (
                        <li key={`${error.code}-${error.message}`}>
                          <strong>{error.code}</strong>: {error.message}
                        </li>
                      ))}
                    </ul>
                  </Notice>
                ) : null}

                {preview.decision === "conflict" ? (
                  <Notice tone="warning" title="Source conflict">
                    <p>
                      A readable definition or source identity already exists. Decide
                      explicitly how to proceed; nothing is written until Apply.
                    </p>
                    <div className="button-row">
                      {preview.targetPlaylistId &&
                      preview.targetRevision !== null &&
                      preview.targetRevision !== undefined ? (
                        <Button
                          onClick={() =>
                            changeMode("replace", {
                              id: preview.targetPlaylistId as string,
                              revision: preview.targetRevision as number,
                            })
                          }
                        >
                          Replace reviewed definition
                        </Button>
                      ) : null}
                      <Button onClick={() => changeMode("copy")}>Import as copy</Button>
                    </div>
                    <p className="muted-block">
                      Replace sends the reviewed target ID and revision. Copy creates a
                      new identity and never reuses the source mapping.
                    </p>
                  </Notice>
                ) : null}
                {preview.decision === "noop" ? (
                  <Notice tone="info" title="No change required">
                    <p>
                      The definition is already identical. Applying may still return the
                      existing identity; this page does not create a duplicate.
                    </p>
                  </Notice>
                ) : null}

                {requiredAcknowledgements.length > 0 ? (
                  <fieldset className="field">
                    <legend>Required acknowledgements</legend>
                    {requiredAcknowledgements.map((code) => (
                      <label key={code}>
                        <input
                          type="checkbox"
                          checked={acknowledged.has(code)}
                          onChange={(event) => {
                            const next = new Set(acknowledged);
                            if (event.currentTarget.checked) next.add(code);
                            else next.delete(code);
                            setAcknowledged(next);
                          }}
                        />
                        {acknowledgementHelp(code)}{" "}
                        <code className="code-inline">{code}</code>
                      </label>
                    ))}
                    <small>
                      Every required acknowledgement must be checked explicitly. Import
                      never enables rating sharing for you.
                    </small>
                  </fieldset>
                ) : null}

                <div className="dialog-actions">
                  <Button
                    variant="primary"
                    icon={<IconUpload size={14} />}
                    pending={applyPending}
                    disabled={!canApply}
                    onClick={() => void apply()}
                  >
                    Apply reviewed plan
                  </Button>
                </div>
                {!canApply ? (
                  <p className="muted-block">
                    Apply is disabled until the plan is applicable, unexpired and every
                    required acknowledgement is checked.
                  </p>
                ) : null}
                <p className="muted-block">
                  A conflict or error is never reported as success. A successful apply
                  returns the authoritative identity; this page then navigates to it.
                </p>
              </>
            ) : (
              <p className="muted-block">
                No plan has been reviewed. The server preview validates schema,
                conversions, conflicts and required acknowledgements before Apply
                becomes available.
              </p>
            )}
          </Panel>
        </div>

        <aside className="stack">
          <Panel title="Import rules">
            <ul className="list-plain">
              <li>Maximum 256 KiB of UTF-8 JSON, one file or pasted text.</li>
              <li>
                The original filename is shown as an untrusted basename; no local
                absolute path is sent.
              </li>
              <li>
                Editing the input, selecting another file, or changing scope or decision
                discards the plan and Apply.
              </li>
              <li>
                Apply uses the displayed plan and one stable idempotency key; a retry
                after an unknown outcome does not duplicate the definition.
              </li>
              <li>
                A static snapshot is a static artifact. Import it through the CLI
                snapshot command; it never becomes a dynamic definition here.
              </li>
              <li>
                Import does not enable community rating sharing, and never widens
                account authority.
              </li>
            </ul>
          </Panel>
          <Panel title="Current selection">
            <KeyValueList
              items={[
                {
                  term: "Scope",
                  value: scope === "catalog" ? "Catalog template" : "Personal",
                },
                { term: "Decision", value: mode },
                { term: "File", value: fileName ?? "Pasted JSON" },
                { term: "Bytes", value: byteCount.toLocaleString() },
                {
                  term: "Policy preview",
                  value: readPolicy(preview?.normalizedDefinition),
                },
              ]}
            />
          </Panel>
        </aside>
      </div>
    </div>
  );
}
