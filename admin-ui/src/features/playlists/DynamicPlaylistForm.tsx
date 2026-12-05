import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Link, useBlocker } from "react-router";
import { Modal } from "@mantine/core";
import {
  IconAlertTriangle,
  IconDeviceFloppy,
  IconPlayerPlay,
} from "@tabler/icons-react";
import { ApiError, isConflict, isNotFound } from "../../api/errors";
import {
  adminCreateDynamicPlaylist,
  adminGetDynamicPlaylist,
  adminSetDynamicPlaylistActive,
  adminUpdateDynamicPlaylist,
  createDynamicPlaylistDefinition,
  getPlaylistMetadata,
  listMqlFields,
  setDynamicPlaylistActive,
  updateDynamicPlaylistDefinition,
} from "../../api/endpoints";
import type { DynamicPlaylistCreate, DynamicPlaylistDefinition } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { Button } from "../../design-system/Button";
import { Notice } from "../../design-system/layout";
import { MutationError } from "../../design-system/AsyncBoundary";
import {
  PLAYLIST_TEMPLATES,
  RESULT_ORDERS,
  applyTemplate,
  catalogUpdateBody,
  copyDraftFromDefinition,
  createBody,
  defaultDraft,
  describeDraftDifferences,
  draftFromDefinition,
  personalUpdateBody,
  policyLabel,
  validateDraftLocal,
  type DraftFieldErrors,
  type PlaylistDraft,
  type PlaylistScope,
  type PlaylistTemplate,
} from "./dynamicPlaylist";
import { MqlEditor } from "./MqlEditor";
import { usePlaylistValidation } from "./usePlaylistValidation";

export type PlaylistFormMode = "create" | "edit";

function sameDraft(left: PlaylistDraft, right: PlaylistDraft): boolean {
  return (
    left.title === right.title &&
    left.description === right.description &&
    left.visibility === right.visibility &&
    left.isActive === right.isActive &&
    left.mqlQuery === right.mqlQuery &&
    left.resultPolicy.order === right.resultPolicy.order &&
    left.resultPolicy.maxTracks === right.resultPolicy.maxTracks
  );
}

function newIdempotencyKey(): string {
  const cryptoApi = globalThis.crypto;
  if (cryptoApi && typeof cryptoApi.randomUUID === "function") {
    return cryptoApi.randomUUID();
  }
  return `create-${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
}

export function DynamicPlaylistForm({
  mode,
  scope,
  initial,
  onScopeChange,
  onSaved,
  onCancel,
  onPreview,
  onDraftChanged,
  previewPending = false,
}: {
  mode: PlaylistFormMode;
  scope: PlaylistScope;
  initial: DynamicPlaylistDefinition | null;
  onScopeChange?: (scope: PlaylistScope) => void;
  onSaved: (definition: DynamicPlaylistDefinition) => void;
  onCancel: () => void;
  onPreview?: (draft: PlaylistDraft) => void;
  onDraftChanged?: (draft: PlaylistDraft) => void;
  previewPending?: boolean;
}) {
  const initialDraft = useMemo(() => {
    if (initial && mode === "edit") return draftFromDefinition(initial);
    if (initial && mode === "create") return copyDraftFromDefinition(initial);
    return defaultDraft();
  }, [initial, mode]);

  const [draft, setDraft] = useState<PlaylistDraft>(initialDraft);
  const [localMode, setLocalMode] = useState<PlaylistFormMode>(mode);
  const [revision, setRevision] = useState<number | null>(initial?.revision ?? null);
  const [localErrors, setLocalErrors] = useState<DraftFieldErrors>({});
  const [submitAttempted, setSubmitAttempted] = useState(false);
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState<ApiError | null>(null);
  const [conflict, setConflict] = useState<{
    server: DynamicPlaylistDefinition;
    differences: string[];
  } | null>(null);
  const [orphaned, setOrphaned] = useState(false);
  const [savedResult, setSavedResult] = useState<DynamicPlaylistDefinition | null>(
    null,
  );
  const [templatePending, setTemplatePending] = useState<PlaylistTemplate | null>(null);
  const [activationPending, setActivationPending] = useState(false);
  const [cancelPending, setCancelPending] = useState(false);
  const [previewChecked, setPreviewChecked] = useState(false);
  const [activeNotice, setActiveNotice] = useState<string | null>(null);
  const idempotencyKey = useRef<string>(newIdempotencyKey());

  const registry = useApiResource((signal) => listMqlFields(signal), "mql-registry");
  const validation = usePlaylistValidation(draft.mqlQuery);

  const dirty = !savedResult && !sameDraft(draft, initialDraft);
  const blocker = useBlocker(dirty);

  const updateDraft = useCallback(
    (next: PlaylistDraft) => {
      setDraft(next);
      setActiveNotice(null);
      setSaveError(null);
      onDraftChanged?.(next);
    },
    [onDraftChanged],
  );

  const patchDraft = (patch: Partial<PlaylistDraft>) => {
    updateDraft({ ...draft, ...patch });
  };

  useEffect(() => {
    if (savedResult) onSaved(savedResult);
  }, [savedResult, onSaved]);

  useEffect(() => {
    if (!dirty) return;
    const handler = (event: BeforeUnloadEvent) => {
      event.preventDefault();
      event.returnValue = "";
    };
    window.addEventListener("beforeunload", handler);
    return () => window.removeEventListener("beforeunload", handler);
  }, [dirty]);

  const checkLocal = (): boolean => {
    const errors = validateDraftLocal(draft);
    setLocalErrors(errors);
    setSubmitAttempted(true);
    return Object.keys(errors).length === 0;
  };

  const ensureServerValid = async (): Promise<boolean> => {
    if (validation.currentIsValid) return true;
    const result = await validation.validateNow();
    setPreviewChecked(true);
    return result?.valid === true;
  };

  const loadConflict = async (error: ApiError) => {
    setSaveError(error);
    try {
      const server =
        scope === "catalog" && initial
          ? await adminGetDynamicPlaylist(initial.id)
          : await getPlaylistMetadata(initial?.id ?? "");
      setConflict({
        server,
        differences: describeDraftDifferences(draft, draftFromDefinition(server)),
      });
      setRevision(server.revision);
    } catch {
      setConflict(null);
    }
  };

  const commit = async (expectedRevision: number | null) => {
    if (saving) return;
    setSaving(true);
    setSaveError(null);
    setConflict(null);
    setOrphaned(false);
    try {
      if (localMode === "create" || !initial) {
        const body = createBody(draft);
        const created =
          scope === "catalog"
            ? await adminCreateDynamicPlaylist(body, idempotencyKey.current)
            : await createDynamicPlaylistDefinition(body, idempotencyKey.current);
        setActiveNotice(
          created.replayed
            ? "The server replayed the original create request; no duplicate definition was created."
            : null,
        );
        const result =
          scope === "catalog"
            ? await adminGetDynamicPlaylist(created.playlistId)
            : await getPlaylistMetadata(created.playlistId);
        setSavedResult(result);
        return;
      }
      if (expectedRevision === null) {
        setSaveError(
          new ApiError({ kind: "contract", status: 0, code: "missing_revision" }),
        );
        return;
      }
      if (scope === "catalog") {
        const body: DynamicPlaylistCreate & { revision: number } = catalogUpdateBody(
          draft,
          expectedRevision,
        );
        const updated = await adminUpdateDynamicPlaylist(initial.id, body);
        let result = updated;
        if (draft.isActive !== initial.isActive) {
          const state = await adminSetDynamicPlaylistActive(initial.id, {
            revision: updated.revision,
            isActive: draft.isActive,
          });
          result = { ...updated, revision: state.revision, isActive: draft.isActive };
        }
        setSavedResult(result);
      } else {
        const updated = await updateDynamicPlaylistDefinition(
          initial.id,
          personalUpdateBody(draft, expectedRevision, {
            description: initial.description ?? null,
          }),
        );
        if (draft.isActive !== initial.isActive) {
          await setDynamicPlaylistActive(initial.id, {
            revision: updated.revision,
            isActive: draft.isActive,
          });
        }
        const result = await getPlaylistMetadata(initial.id);
        setSavedResult(result);
      }
    } catch (caught) {
      if (isNotFound(caught)) {
        setOrphaned(true);
        setSaveError(
          caught instanceof ApiError
            ? caught
            : new ApiError({ kind: "http", status: 404, code: "not_found" }),
        );
      } else if (
        isConflict(caught) &&
        caught instanceof ApiError &&
        caught.code === "revision_conflict"
      ) {
        await loadConflict(caught);
      } else {
        setSaveError(
          caught instanceof ApiError
            ? caught
            : new ApiError({
                kind: "contract",
                status: 0,
                code: "unexpected_error",
                cause: caught,
              }),
        );
      }
    } finally {
      setSaving(false);
    }
  };

  const requestSave = async () => {
    if (!checkLocal()) return;
    if (!(await ensureServerValid())) return;
    const enablingExistingInactive =
      localMode === "edit" && initial !== null && !initial.isActive && draft.isActive;
    if (enablingExistingInactive) {
      setActivationPending(true);
      return;
    }
    await commit(revision);
  };

  const requestPreview = async () => {
    if (!onPreview) return;
    if (!checkLocal()) return;
    if (!(await ensureServerValid())) return;
    onPreview(draft);
  };

  const applyTemplateChoice = (template: PlaylistTemplate) => {
    updateDraft(applyTemplate(draft, template));
    setTemplatePending(null);
  };

  const requestTemplate = (template: PlaylistTemplate) => {
    if (draft.mqlQuery.trim().length > 0 && draft.mqlQuery !== template.mql) {
      setTemplatePending(template);
      return;
    }
    applyTemplateChoice(template);
  };

  const requestCancel = () => {
    if (dirty) {
      setCancelPending(true);
      return;
    }
    onCancel();
  };

  const reloadServer = () => {
    if (!conflict) return;
    setDraft(draftFromDefinition(conflict.server));
    setRevision(conflict.server.revision);
    setConflict(null);
    setSaveError(null);
  };

  /** A read after an unknown save outcome, never an automatic resubmission. */
  const reReadServer = async () => {
    if (!initial) return;
    try {
      const server =
        scope === "catalog"
          ? await adminGetDynamicPlaylist(initial.id)
          : await getPlaylistMetadata(initial.id);
      setConflict({
        server,
        differences: describeDraftDifferences(draft, draftFromDefinition(server)),
      });
      setRevision(server.revision);
    } catch (caught) {
      setSaveError(
        caught instanceof ApiError
          ? caught
          : new ApiError({ kind: "contract", status: 0, code: "unexpected_error" }),
      );
    }
  };

  const reapplyDraft = async () => {
    if (!conflict) return;
    const reviewedRevision = conflict.server.revision;
    setRevision(reviewedRevision);
    setConflict(null);
    await commit(reviewedRevision);
  };

  const copyDraftToNew = () => {
    setLocalMode("create");
    setRevision(null);
    setOrphaned(false);
    setSaveError(null);
    setSavedResult(null);
    idempotencyKey.current = newIdempotencyKey();
  };

  const fieldError = (key: keyof DraftFieldErrors) =>
    submitAttempted ? localErrors[key] : undefined;

  const titleError = fieldError("title");
  const descriptionError = fieldError("description");
  const maxTracksError = fieldError("maxTracks");
  const mqlFieldError = previewChecked
    ? (fieldError("mqlQuery") ??
      (validation.validation && !validation.validation.valid
        ? "The server rejected this predicate."
        : undefined))
    : fieldError("mqlQuery");
  const errorCount = submitAttempted ? Object.keys(localErrors).length : 0;

  return (
    <>
      <form
        className="stack"
        onSubmit={(event) => {
          event.preventDefault();
          void requestSave();
        }}
        aria-describedby="playlist-form-help"
        noValidate
      >
        {errorCount > 0 ? (
          <Notice
            tone="danger"
            title={`Fix ${errorCount} field${errorCount === 1 ? "" : "s"}`}
          >
            <ul>
              {Object.entries(localErrors).map(([key, message]) => (
                <li key={key}>
                  <a href={`#playlist-field-${key}`}>{message}</a>
                </li>
              ))}
            </ul>
          </Notice>
        ) : null}

        <div className="form-grid">
          <div className="field">
            <label htmlFor="playlist-field-title">
              Title <span className="field-required">*</span>
            </label>
            <input
              id="playlist-field-title"
              value={draft.title}
              maxLength={400}
              autoComplete="off"
              aria-required="true"
              aria-invalid={Boolean(titleError) || undefined}
              onChange={(event) => patchDraft({ title: event.currentTarget.value })}
            />
            <small>{Array.from(draft.title.trim()).length} of 200 characters</small>
            {titleError ? (
              <span className="field-error" role="alert">
                {titleError}
              </span>
            ) : null}
          </div>

          <div className="field">
            <label htmlFor="playlist-field-description">Description</label>
            <textarea
              id="playlist-field-description"
              value={draft.description}
              rows={3}
              aria-invalid={Boolean(descriptionError) || undefined}
              onChange={(event) =>
                patchDraft({ description: event.currentTarget.value })
              }
            />
            <small>
              {Array.from(draft.description).length} of 2,000 characters. Clearing the
              field removes the stored description on save.
            </small>
            {descriptionError ? (
              <span className="field-error" role="alert">
                {descriptionError}
              </span>
            ) : null}
          </div>
        </div>

        <div className="form-grid">
          <div className="field">
            <label htmlFor="playlist-field-scope">Management scope</label>
            {localMode === "create" && onScopeChange ? (
              <select
                id="playlist-field-scope"
                value={scope}
                onChange={(event) =>
                  onScopeChange(event.currentTarget.value as PlaylistScope)
                }
              >
                <option value="catalog">
                  Catalog template — maintained by catalog administrators
                </option>
                <option value="personal">
                  My personal definition — personal owner authority
                </option>
              </select>
            ) : (
              <input
                id="playlist-field-scope"
                value={
                  scope === "catalog" ? "Catalog template" : "My personal definition"
                }
                readOnly
              />
            )}
            <small>
              {localMode === "edit"
                ? "Scope is immutable after creation. Use Copy to move a definition to another scope."
                : scope === "catalog"
                  ? "A catalog template is maintainable by any effective catalog administrator and evaluates with each listener's own context."
                  : "A personal definition is owned by you. Other listeners see it only when it is active and public."}
            </small>
          </div>

          <div className="field">
            <label htmlFor="playlist-field-visibility">Visibility</label>
            <select
              id="playlist-field-visibility"
              value={draft.visibility}
              onChange={(event) =>
                patchDraft({
                  visibility: event.currentTarget.value as "private" | "public",
                })
              }
            >
              <option value="private">Private — not shown in discovery</option>
              <option value="public">Public — discoverable when active</option>
            </select>
            <small>
              A public definition still evaluates with the viewing listener&apos;s
              private preference and history facts.
            </small>
          </div>
        </div>

        <div className="field">
          <label htmlFor="playlist-field-active">
            <input
              id="playlist-field-active"
              type="checkbox"
              checked={draft.isActive}
              onChange={(event) =>
                patchDraft({ isActive: event.currentTarget.checked })
              }
            />{" "}
            Active
          </label>
          <small>
            New definitions default to inactive. An inactive definition keeps its
            identity and artwork, disappears from listener discovery and cannot start
            saved evaluations, but remains editable, exportable and reactivatable.
          </small>
        </div>

        <div className="field">
          <label htmlFor="playlist-field-mql-version">MQL version</label>
          <input id="playlist-field-mql-version" value="mql/1" readOnly />
        </div>

        <div className="chip-row" aria-label="Playlist templates">
          {PLAYLIST_TEMPLATES.map((template) => (
            <Button
              key={template.key}
              compact
              onClick={() => requestTemplate(template)}
              title={template.scopeNote}
            >
              {template.label}
            </Button>
          ))}
        </div>

        <MqlEditor
          value={draft.mqlQuery}
          onChange={(value) => patchDraft({ mqlQuery: value })}
          fields={registry.data?.fields ?? []}
          fieldsLoading={registry.status === "loading"}
          fieldsError={registry.error}
          onReloadFields={registry.reload}
          validation={validation.validation}
          validating={validation.validating}
          serverError={validation.error}
          fieldError={mqlFieldError}
          disabled={saving}
          onValidate={() => void validation.validateNow()}
        />

        <div className="form-grid">
          <div className="field">
            <label htmlFor="playlist-field-order">Result order</label>
            <select
              id="playlist-field-order"
              value={draft.resultPolicy.order}
              onChange={(event) =>
                patchDraft({
                  resultPolicy: {
                    ...draft.resultPolicy,
                    order: event.currentTarget
                      .value as PlaylistDraft["resultPolicy"]["order"],
                  },
                })
              }
            >
              {RESULT_ORDERS.map((order) => (
                <option key={order.value} value={order.value}>
                  {order.label} — {order.hint}
                </option>
              ))}
            </select>
            <small>Random order is stable across the pages of one evaluation.</small>
          </div>

          <div className="field">
            <label htmlFor="playlist-field-max-tracks">Maximum Tracks</label>
            <input
              id="playlist-field-max-tracks"
              type="number"
              min={1}
              max={1000}
              step={1}
              value={draft.resultPolicy.maxTracks}
              aria-invalid={Boolean(maxTracksError) || undefined}
              onChange={(event) =>
                patchDraft({
                  resultPolicy: {
                    ...draft.resultPolicy,
                    maxTracks: Number(event.currentTarget.value),
                  },
                })
              }
            />
            <small>Whole number from 1 to 1,000; independent of page size.</small>
            {maxTracksError ? (
              <span className="field-error" role="alert">
                {maxTracksError}
              </span>
            ) : null}
          </div>
        </div>

        <div className="form-summary" aria-live="polite">
          {draft.resultPolicy.order === "random" ? (
            <span className="chip">Random · new shuffle is explicit</span>
          ) : null}
          <span className="chip">Policy: {policyLabel(draft.resultPolicy)}</span>
          {scope === "catalog" ? (
            <span className="chip">Catalog template · evaluated per listener</span>
          ) : (
            <span className="chip">Personal · current account</span>
          )}
        </div>

        <p id="playlist-form-help" className="muted-block">
          Validation never saves, activates or evaluates. The API validates again when
          this form saves, and an empty evaluated result is not a save error.
        </p>

        {activeNotice ? (
          <Notice tone="success" title="Definition saved">
            <p>{activeNotice}</p>
          </Notice>
        ) : null}
        {orphaned ? (
          <Notice tone="warning" title="This definition no longer exists">
            <p>
              The server removed or retired this definition, so the local draft was not
              overwritten. Copy the draft to a new playlist to preserve it; nothing was
              created automatically.
            </p>
            <Button onClick={copyDraftToNew}>Copy draft to new playlist</Button>
          </Notice>
        ) : null}
        {conflict ? (
          <Notice tone="warning" title="The definition changed while you were editing">
            <p>
              Your draft was kept. The server is at revision {conflict.server.revision}.
              Review the differences before choosing whether to reload or reapply.
            </p>
            <p>
              Different fields:{" "}
              {conflict.differences.length > 0
                ? conflict.differences.join(", ")
                : "none detected in the editable fields"}
              .
            </p>
            <div className="button-row">
              <Button onClick={reloadServer}>Reload server version</Button>
              <Button onClick={() => void reapplyDraft()}>
                Reapply my draft to revision {conflict.server.revision}
              </Button>
            </div>
          </Notice>
        ) : null}
        {saveError && !orphaned ? (
          <>
            <MutationError
              error={saveError}
              title={
                saveError.code === "personal_policy_unavailable"
                  ? "The result policy could not be saved"
                  : undefined
              }
              onReRead={initial && !conflict ? () => void reReadServer() : undefined}
            />
            {!initial && !conflict ? (
              <div className="button-row">
                <Button onClick={() => void commit(revision)}>
                  Retry save with the same idempotency key
                </Button>
              </div>
            ) : null}
          </>
        ) : null}

        <div className="form-actions">
          <Button onClick={requestCancel} disabled={saving}>
            Cancel
          </Button>
          {onPreview ? (
            <Button
              icon={<IconPlayerPlay size={14} />}
              pending={previewPending}
              onClick={() => void requestPreview()}
              disabled={saving || draft.mqlQuery.trim().length === 0}
            >
              Preview
            </Button>
          ) : null}
          <Button
            variant="primary"
            icon={<IconDeviceFloppy size={14} />}
            pending={saving}
            onClick={() => void requestSave()}
            disabled={validation.validating}
          >
            {localMode === "create"
              ? draft.isActive
                ? "Save and activate"
                : "Save inactive"
              : "Save changes"}
          </Button>
        </div>
        <p className="muted-block">
          <Link to={`/library/playlists`}>Back to Dynamic Playlists</Link>
        </p>
      </form>

      <Modal
        opened={templatePending !== null}
        onClose={() => setTemplatePending(null)}
        title={<span className="dialog-title">Replace the current MQL source?</span>}
        size="md"
        closeOnClickOutside
      >
        {templatePending ? (
          <div className="stack-sm">
            <p>
              The template <strong>{templatePending.label}</strong> will replace the
              current nonempty source. This local confirmation is the only protection;
              nothing was changed on the server.
            </p>
            <div className="dialog-entity">
              <strong>New predicate</strong>
              <span className="mono-block">{templatePending.mql}</span>
              <div className="muted-block">
                Policy: {policyLabel(templatePending.policy)}
              </div>
            </div>
            <p className="muted-block">{templatePending.scopeNote}</p>
            <div className="dialog-actions">
              <Button onClick={() => setTemplatePending(null)}>Cancel</Button>
              <Button
                variant="primary"
                onClick={() => applyTemplateChoice(templatePending)}
              >
                Replace source
              </Button>
            </div>
          </div>
        ) : null}
      </Modal>

      <Modal
        opened={activationPending}
        onClose={() => setActivationPending(false)}
        title={<span className="dialog-title">Activate this definition?</span>}
        size="md"
      >
        <div className="stack-sm">
          <p>
            Activating makes this definition available to listener discovery and allows
            saved evaluations to start. Review what will become active:
          </p>
          <div className="dialog-entity">
            <strong>{draft.title.trim() || "Untitled definition"}</strong>
            <span className="mono-block">{initial?.id}</span>
            <div className="muted-block">
              Visibility: {draft.visibility} · {policyLabel(draft.resultPolicy)}
            </div>
            <div className="muted-block">
              {scope === "catalog"
                ? "Listener scope: current listener for preference/history; community population only where the predicate asks."
                : "Personal definition for your own account."}
            </div>
          </div>
          <div className="dialog-actions">
            <Button onClick={() => setActivationPending(false)}>Cancel</Button>
            <Button
              variant="primary"
              pending={saving}
              onClick={() => {
                setActivationPending(false);
                void commit(revision);
              }}
            >
              Activate and save
            </Button>
          </div>
        </div>
      </Modal>

      <Modal
        opened={blocker.state === "blocked"}
        onClose={() => blocker.reset?.()}
        title={<span className="dialog-title">Discard unsaved changes?</span>}
        size="md"
      >
        <div className="stack-sm">
          <p>
            <IconAlertTriangle size={15} aria-hidden="true" /> This definition draft has
            not been saved. Leaving this page discards it from component memory; Melodee
            does not store the draft in the browser.
          </p>
          <div className="dialog-actions">
            <Button onClick={() => blocker.reset?.()}>Stay on this page</Button>
            <Button variant="danger" onClick={() => blocker.proceed?.()}>
              Discard and leave
            </Button>
          </div>
        </div>
      </Modal>

      <Modal
        opened={cancelPending}
        onClose={() => setCancelPending(false)}
        title={<span className="dialog-title">Discard this draft?</span>}
        size="md"
      >
        <div className="stack-sm">
          <p>
            Your unsaved changes will be discarded. This does not affect the server.
          </p>
          <div className="dialog-actions">
            <Button onClick={() => setCancelPending(false)}>Keep editing</Button>
            <Button
              variant="danger"
              onClick={() => {
                setCancelPending(false);
                onCancel();
              }}
            >
              Discard draft
            </Button>
          </div>
        </div>
      </Modal>
    </>
  );
}
