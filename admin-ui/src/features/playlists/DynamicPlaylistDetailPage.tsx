import { useState } from "react";
import { Link, useNavigate, useParams } from "react-router";
import {
  IconArrowLeft,
  IconDownload,
  IconEdit,
  IconPhoto,
  IconPlayerPlay,
  IconPlus,
  IconRefresh,
  IconTrash,
} from "@tabler/icons-react";
import { ApiError, isAborted } from "../../api/errors";
import {
  adminDeleteDynamicPlaylist,
  adminExportDynamicPlaylistDefinition,
  adminSetDynamicPlaylistActive,
  exportDynamicPlaylistDefinition,
  getPlaylistMetadata,
  retireDynamicPlaylistDefinition,
  setDynamicPlaylistActive,
} from "../../api/endpoints";
import type { DynamicPlaylistDefinition } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { usePageTitle } from "../../shared/usePageTitle";
import { downloadJson } from "../../shared/download";
import { formatDateTime } from "../../shared/format";
import {
  PageHeader,
  Panel,
  Notice,
  StatusPill,
  KeyValueList,
} from "../../design-system/layout";
import { AsyncBoundary, MutationError } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import {
  definitionFilename,
  draftFromDefinition,
  policyLabel,
  usesCommunityScope,
  type PlaylistDraft,
} from "./dynamicPlaylist";
import { PlaylistEvaluationPanel } from "./PlaylistEvaluationPanel";
import { PlaylistExportDialog } from "./PlaylistExportDialog";
import { usePlaylistEvaluation } from "./usePlaylistEvaluation";

function scopeLabel(definition: DynamicPlaylistDefinition): string {
  return definition.managementScope === "catalog"
    ? "Catalog template"
    : "Personal definition";
}

/** Metadata-first detail. The query is never executed to render this page. */
export function DynamicPlaylistDetailPage() {
  const { playlistId } = useParams();
  usePageTitle("Dynamic Playlist");
  const navigate = useNavigate();
  const metadata = useApiResource<DynamicPlaylistDefinition>(
    (signal) => getPlaylistMetadata(playlistId ?? "", signal),
    `dynamic-playlist:${playlistId ?? ""}`,
  );
  const evaluation = usePlaylistEvaluation();
  const [stateTarget, setStateTarget] = useState<boolean | null>(null);
  const [deleteOpen, setDeleteOpen] = useState(false);
  const [exportOpen, setExportOpen] = useState(false);
  const [exportError, setExportError] = useState<ApiError | null>(null);
  const [downloading, setDownloading] = useState(false);

  const definition = metadata.data;
  const stateMutation = useMutation((desired: boolean) => {
    if (!definition) throw new Error("definition unavailable");
    return definition.managementScope === "catalog"
      ? adminSetDynamicPlaylistActive(definition.id, {
          revision: definition.revision,
          isActive: desired,
        })
      : setDynamicPlaylistActive(definition.id, {
          revision: definition.revision,
          isActive: desired,
        });
  });
  const deleteMutation = useMutation(() => {
    if (!definition) throw new Error("definition unavailable");
    return definition.managementScope === "catalog"
      ? adminDeleteDynamicPlaylist(definition.id, definition.revision)
      : retireDynamicPlaylistDefinition(definition.id, definition.revision);
  });

  const applyState = async () => {
    if (stateTarget === null) return;
    const result = await stateMutation.run(stateTarget);
    if (result) {
      setStateTarget(null);
      evaluation.cancel();
      metadata.reload();
    }
  };

  const applyDelete = async () => {
    const result = await deleteMutation.run();
    if (result !== null) {
      setDeleteOpen(false);
      evaluation.cancel();
      const tab = definition?.managementScope === "catalog" ? "catalog" : "mine";
      navigate(`/library/playlists?tab=${tab}`);
    }
  };

  const downloadDefinition = async () => {
    if (!definition) return;
    setDownloading(true);
    setExportError(null);
    try {
      const document =
        definition.managementScope === "catalog"
          ? await adminExportDynamicPlaylistDefinition(
              definition.id,
              definition.revision,
            )
          : await exportDynamicPlaylistDefinition(definition.id, definition.revision);
      downloadJson(definitionFilename(definition.title), document);
    } catch (caught) {
      if (isAborted(caught)) return;
      setExportError(
        caught instanceof ApiError
          ? caught
          : new ApiError({ kind: "contract", status: 0, code: "unexpected_error" }),
      );
    } finally {
      setDownloading(false);
    }
  };

  const previewDraft = (draft: PlaylistDraft) => {
    if (!definition) return;
    if (definition.isActive && definition.resultPolicy) {
      void evaluation.startSaved({
        playlistId: definition.id,
        revision: definition.revision,
        mode: evaluation.mode,
      });
      return;
    }
    void evaluation.startDraft({
      scope: definition.managementScope,
      draft: {
        title: draft.title.trim(),
        ...(draft.description.trim() ? { description: draft.description } : {}),
        visibility: draft.visibility,
        isActive: draft.isActive,
        mqlVersion: "mql/1",
        mqlQuery: draft.mqlQuery.trim(),
        resultPolicy: draft.resultPolicy,
      },
      mode: evaluation.mode,
    });
  };

  const previewBlockedReason = !definition
    ? undefined
    : definition.resultPolicy === null
      ? "Save an explicit result policy before evaluating this legacy definition."
      : definition.isActive
        ? definition.permissions.canEvaluate
          ? undefined
          : "The server does not permit this account to evaluate this definition."
        : definition.permissions.canPreviewDraft
          ? undefined
          : "The server does not permit a draft preview for this definition.";

  return (
    <div className="stack">
      <PageHeader
        eyebrow="Library · Dynamic Playlists"
        title={definition?.title ?? "Dynamic Playlist"}
        description={
          definition
            ? `${scopeLabel(definition)} · revision ${definition.revision}`
            : "Definition metadata"
        }
        actions={
          <div className="button-row">
            <LinkButton to="/library/playlists" icon={<IconArrowLeft size={14} />}>
              All playlists
            </LinkButton>
            {definition?.permissions.canEdit ? (
              <LinkButton
                variant="primary"
                to={`/library/playlists/${definition.id}/edit`}
                icon={<IconEdit size={14} />}
              >
                Edit
              </LinkButton>
            ) : null}
            {definition?.permissions.canCopy ? (
              <LinkButton
                to={`/library/playlists/new?scope=${
                  definition.managementScope === "catalog" ? "catalog" : "personal"
                }&copyFrom=${definition.id}`}
                icon={<IconPlus size={14} />}
              >
                Duplicate
              </LinkButton>
            ) : null}
            {definition?.permissions.canExportDefinition ? (
              <Button
                icon={<IconDownload size={14} />}
                pending={downloading}
                onClick={() => void downloadDefinition()}
              >
                Export definition
              </Button>
            ) : null}
            {definition?.permissions.canExportSnapshot ? (
              <Button
                icon={<IconDownload size={14} />}
                onClick={() => setExportOpen(true)}
              >
                Export snapshot
              </Button>
            ) : null}
            {definition?.permissions.canManageArtwork ? (
              <LinkButton
                to={`/library/artwork/playlist/${definition.id}`}
                icon={<IconPhoto size={14} />}
              >
                Manage cover
              </LinkButton>
            ) : null}
            {definition?.permissions.canActivate ? (
              <Button
                icon={<IconRefresh size={14} />}
                onClick={() => setStateTarget(!definition.isActive)}
              >
                {definition.isActive ? "Deactivate" : "Activate"}
              </Button>
            ) : null}
            {definition?.permissions.canDelete ? (
              <Button
                variant="danger"
                icon={<IconTrash size={14} />}
                onClick={() => setDeleteOpen(true)}
              >
                Delete
              </Button>
            ) : null}
          </div>
        }
      />

      <AsyncBoundary
        status={metadata.status}
        error={metadata.error}
        data={metadata.data}
        onRetry={metadata.reload}
        stale={metadata.stale}
        updatedAt={metadata.updatedAt}
        forbiddenCapability="catalog administration"
      >
        {definition ? (
          <>
            {exportError ? (
              <MutationError error={exportError} onReRead={metadata.reload} />
            ) : null}

            <div className="split">
              <div className="stack">
                <Panel title="Definition" id="playlist-definition">
                  <div className="chips" aria-label="Definition state">
                    <StatusPill
                      tone={definition.isActive ? "success" : "neutral"}
                      label={definition.isActive ? "Active" : "Inactive"}
                    />
                    <StatusPill
                      tone={definition.visibility === "public" ? "info" : "neutral"}
                      label={definition.visibility === "public" ? "Public" : "Private"}
                    />
                    <span className="chip">{scopeLabel(definition)}</span>
                    <span className="chip">Revision {definition.revision}</span>
                    {definition.resultPolicy === null ? (
                      <span className="chip">Legacy result policy</span>
                    ) : null}
                    {usesCommunityScope(definition.mqlQuery) ? (
                      <span className="chip">Community fields</span>
                    ) : null}
                  </div>
                  <p className="muted-block">
                    {definition.description || "No description was provided."}
                  </p>
                  {!definition.isActive ? (
                    <Notice tone="info" title="Inactive definition">
                      <p>
                        This definition keeps its identity, metadata and artwork, but it
                        is absent from listener discovery and cannot start saved
                        evaluations. It remains editable, exportable and reactivatable.
                        An inactive draft can be previewed explicitly below.
                      </p>
                    </Notice>
                  ) : null}
                  {definition.resultPolicy === null ? (
                    <Notice tone="warning" title="Legacy result policy">
                      <p>
                        This record predates the explicit result policy. No bounded
                        Track table is shown and a saved evaluation cannot start until
                        an explicit order and maximum are saved.{" "}
                        {definition.permissions.canEdit
                          ? "Use Edit to upgrade the policy; the server reports the existing behavior until then."
                          : "A catalog administrator can upgrade it."}
                      </p>
                      {definition.permissions.canEdit ? (
                        <LinkButton to={`/library/playlists/${definition.id}/edit`}>
                          Upgrade policy
                        </LinkButton>
                      ) : null}
                    </Notice>
                  ) : null}

                  <KeyValueList
                    items={[
                      {
                        term: "Definition id",
                        value: <span className="mono-block">{definition.id}</span>,
                      },
                      {
                        term: "Owner / creator",
                        value: <span className="mono-block">{definition.ownerId}</span>,
                      },
                      {
                        term: "Management scope",
                        value: scopeLabel(definition),
                      },
                      { term: "Visibility", value: definition.visibility },
                      { term: "Active", value: definition.isActive ? "Yes" : "No" },
                      { term: "MQL version", value: definition.mqlVersion },
                      {
                        term: "Result policy",
                        value: policyLabel(definition.resultPolicy),
                      },
                      {
                        term: "Updated",
                        value: formatDateTime(definition.updatedAtMillis),
                      },
                      {
                        term: "Permissions",
                        value: [
                          definition.permissions.canEdit ? "edit" : null,
                          definition.permissions.canDelete ? "delete" : null,
                          definition.permissions.canActivate ? "activate" : null,
                          definition.permissions.canEvaluate ? "evaluate" : null,
                          definition.permissions.canExportDefinition
                            ? "export definition"
                            : null,
                          definition.permissions.canExportSnapshot
                            ? "export snapshot"
                            : null,
                          definition.permissions.canCopy ? "copy" : null,
                          definition.permissions.canManageArtwork ? "artwork" : null,
                        ]
                          .filter(Boolean)
                          .join(", "),
                      },
                    ]}
                  />

                  <h3 className="section-title">MQL source</h3>
                  {definition.mqlQuery ? (
                    <pre className="mono-block code-block" aria-label="MQL source">
                      {definition.mqlQuery}
                    </pre>
                  ) : (
                    <p className="muted-block">
                      No stored MQL source is exposed for this definition.
                    </p>
                  )}
                  <p className="muted-block">
                    This is definition metadata. The page did not execute the query.
                    Evaluation begins only from the explicit Preview action.
                  </p>
                </Panel>

                <PlaylistEvaluationPanel
                  controller={evaluation}
                  scope={definition.managementScope}
                  communityScope={usesCommunityScope(definition.mqlQuery)}
                  previewLabel={
                    definition.isActive ? "Preview results" : "Preview inactive draft"
                  }
                  onPreview={() => previewDraft(draftFromDefinition(definition))}
                  canStart={!previewBlockedReason}
                  startDisabledReason={previewBlockedReason}
                  legacyPolicy={definition.resultPolicy === null}
                  evaluatedFor="your account"
                />
              </div>

              <aside className="stack">
                <Panel title="Actions and authority">
                  <p className="muted-block">
                    Every action below is offered only when the server-derived
                    permission is true. Hiding an action does not authorize it; the API
                    rechecks the account, credential scope and resource.
                  </p>
                  <ul className="list-plain">
                    <li>
                      <Link to={`/library/playlists/${definition.id}/edit`}>
                        Editor
                      </Link>{" "}
                      — revision-bound form with validation and preview.
                    </li>
                    <li>
                      <Link to={`/library/artwork/playlist/${definition.id}`}>
                        Artwork management
                      </Link>{" "}
                      — reuses the existing OwnerArtworkPanel pipeline; image bytes are
                      never stored in the definition.
                    </li>
                    <li>
                      <Button
                        compact
                        icon={<IconPlayerPlay size={13} />}
                        onClick={() => previewDraft(draftFromDefinition(definition))}
                        disabled={Boolean(previewBlockedReason)}
                      >
                        {definition.isActive
                          ? "Preview results"
                          : "Preview inactive draft"}
                      </Button>
                    </li>
                  </ul>
                </Panel>
                <Panel title="Snapshot export">
                  <p className="muted-block">
                    A snapshot is a static artifact of one current-account evaluation.
                    It is not a definition export and does not create a static playlist.
                    The full ordered result and cap are shown before download.
                  </p>
                  <Button
                    icon={<IconDownload size={14} />}
                    onClick={() => setExportOpen(true)}
                    disabled={!definition.permissions.canExportSnapshot}
                  >
                    Review and export snapshot
                  </Button>
                </Panel>
              </aside>
            </div>
          </>
        ) : null}
      </AsyncBoundary>

      <ConfirmDialog
        opened={stateTarget !== null}
        title={
          stateTarget ? "Activate this definition?" : "Deactivate this definition?"
        }
        intro={
          definition && stateTarget !== null
            ? `${definition.title} will be explicitly ${
                stateTarget ? "activated" : "deactivated"
              } at revision ${definition.revision}.`
            : undefined
        }
        entity={
          definition
            ? {
                label: definition.title,
                value: definition.id,
                detail: `${scopeLabel(definition)} · ${policyLabel(
                  definition.resultPolicy,
                )}`,
              }
            : undefined
        }
        consequence={
          stateTarget
            ? "An active definition is discoverable by listeners and saved evaluations may start; it uses each listener's own context."
            : "A deactivated definition stays editable and keeps its artwork, but disappears from listener discovery. Existing saved evaluations fail their next read. No Track file or listener state is deleted."
        }
        confirmLabel={stateTarget ? "Activate now" : "Deactivate now"}
        pending={stateMutation.pending}
        error={stateMutation.error}
        onCancel={() => setStateTarget(null)}
        onConfirm={() => void applyState()}
      />

      <ConfirmDialog
        opened={deleteOpen}
        title="Retire this definition?"
        intro={
          definition
            ? `${definition.title} will be retired at revision ${definition.revision}.`
            : undefined
        }
        entity={
          definition
            ? {
                label: definition.title,
                value: definition.id,
                detail: `${scopeLabel(definition)} · ${policyLabel(
                  definition.resultPolicy,
                )}`,
              }
            : undefined
        }
        consequence="Retirement is not deactivation. A retired definition cannot be reactivated; the identity and saved evaluations leave ordinary management. No Track file or listener state is deleted."
        confirmLabel="Retire definition"
        destructive
        pending={deleteMutation.pending}
        error={deleteMutation.error}
        onCancel={() => setDeleteOpen(false)}
        onConfirm={() => void applyDelete()}
        onResolveConflict={metadata.reload}
      >
        {definition?.permissions.canActivate ? (
          <Button
            onClick={() => {
              setDeleteOpen(false);
              setStateTarget(false);
            }}
          >
            Deactivate instead
          </Button>
        ) : null}
      </ConfirmDialog>

      {definition ? (
        <PlaylistExportDialog
          opened={exportOpen}
          definition={definition}
          currentEvaluationId={evaluation.page?.evaluationId ?? null}
          onClose={() => setExportOpen(false)}
        />
      ) : null}
    </div>
  );
}
