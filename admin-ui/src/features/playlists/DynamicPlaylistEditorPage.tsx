import { useCallback, useState } from "react";
import { useNavigate, useParams, useSearchParams } from "react-router";
import { IconArrowLeft } from "@tabler/icons-react";
import { getPlaylistMetadata } from "../../api/endpoints";
import type { DynamicPlaylistDefinition } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import { PageHeader, Notice } from "../../design-system/layout";
import { AsyncBoundary } from "../../design-system/AsyncBoundary";
import { LinkButton } from "../../design-system/Button";
import {
  previewBody,
  usesCommunityScope,
  type PlaylistDraft,
  type PlaylistScope,
} from "./dynamicPlaylist";
import { DynamicPlaylistForm } from "./DynamicPlaylistForm";
import { PlaylistEvaluationPanel } from "./PlaylistEvaluationPanel";
import { usePlaylistEvaluation } from "./usePlaylistEvaluation";

function parseScope(value: string | null): PlaylistScope {
  return value === "personal" ? "personal" : "catalog";
}

/** Revision-bound new/copy/edit route. Draft state stays in component memory. */
export function DynamicPlaylistEditorPage() {
  const { playlistId } = useParams();
  const [searchParams, setSearchParams] = useSearchParams();
  const navigate = useNavigate();
  const editing = Boolean(playlistId);
  const copyFrom = searchParams.get("copyFrom");
  const sourceId = editing ? playlistId : copyFrom;
  const requestedScope = parseScope(searchParams.get("scope"));
  usePageTitle(editing ? "Edit Dynamic Playlist" : "New Dynamic Playlist");

  const metadata = useApiResource<DynamicPlaylistDefinition>(
    (signal) => getPlaylistMetadata(sourceId ?? "", signal),
    `dynamic-playlist-editor:${sourceId ?? ""}`,
    { enabled: Boolean(sourceId) },
  );
  const evaluation = usePlaylistEvaluation();
  const [previewRequested, setPreviewRequested] = useState(false);
  const [latestDraft, setLatestDraft] = useState<PlaylistDraft | null>(null);

  const scope: PlaylistScope = editing
    ? (metadata.data?.managementScope ?? requestedScope)
    : requestedScope;

  const onScopeChange = (next: PlaylistScope) => {
    const params = new URLSearchParams(searchParams);
    params.set("scope", next);
    setSearchParams(params, { replace: true });
    if (evaluation.hasSession) evaluation.cancel();
  };

  const onSaved = useCallback(
    (definition: DynamicPlaylistDefinition) => {
      navigate(`/library/playlists/${definition.id}`, { replace: true });
    },
    [navigate],
  );

  const startPreview = async (draft: PlaylistDraft) => {
    setLatestDraft(draft);
    setPreviewRequested(true);
    await evaluation.startDraft({
      scope,
      draft: previewBody(draft),
      mode: evaluation.mode,
    });
  };

  const onDraftChanged = (draft: PlaylistDraft) => {
    setLatestDraft(draft);
    if (evaluation.hasSession || evaluation.status !== "idle") {
      evaluation.cancel();
      setPreviewRequested(false);
    }
  };

  const renderForm = (initial: DynamicPlaylistDefinition | null) => (
    <div className="stack">
      <DynamicPlaylistForm
        mode={editing ? "edit" : "create"}
        scope={scope}
        initial={initial}
        onScopeChange={editing ? undefined : onScopeChange}
        onSaved={onSaved}
        onCancel={() => navigate("/library/playlists")}
        onPreview={(draft) => void startPreview(draft)}
        onDraftChanged={onDraftChanged}
        previewPending={evaluation.status === "starting"}
      />
      {previewRequested || evaluation.status !== "idle" ? (
        <PlaylistEvaluationPanel
          controller={evaluation}
          scope={scope}
          communityScope={usesCommunityScope(latestDraft?.mqlQuery ?? "")}
          previewLabel={editing ? "Preview current draft" : "Preview draft"}
          onPreview={() => {
            if (!latestDraft) return;
            void startPreview(latestDraft);
          }}
          canStart={Boolean(latestDraft)}
          startDisabledReason={
            latestDraft
              ? undefined
              : "Change a field or press Preview in the form to review the draft."
          }
          title="Draft evaluation preview"
          evaluatedFor="your account"
        />
      ) : null}
    </div>
  );

  const editingBlocked =
    editing && metadata.data !== null && !metadata.data.permissions.canEdit;

  return (
    <div className="stack">
      <PageHeader
        eyebrow="Library · Dynamic Playlists"
        title={
          editing ? "Edit definition" : copyFrom ? "Copy definition" : "New definition"
        }
        description={
          editing
            ? "Saving is bound to the displayed revision. Scope is immutable."
            : "New definitions default to private, inactive, random order and 100 Tracks. Choosing a template never publishes or activates the draft."
        }
        actions={
          <LinkButton to="/library/playlists" icon={<IconArrowLeft size={14} />}>
            Cancel and return
          </LinkButton>
        }
      />

      {editingBlocked ? (
        <Notice tone="warning" title="Editing is not permitted">
          <p>
            The server reports that this account may not edit this definition. The
            definition stays readable; no request to change it is made.
          </p>
          <LinkButton to={`/library/playlists/${playlistId}`}>
            View definition
          </LinkButton>
        </Notice>
      ) : !editing && !copyFrom ? (
        renderForm(null)
      ) : (
        <AsyncBoundary
          status={metadata.status}
          error={metadata.error}
          data={metadata.data}
          onRetry={metadata.reload}
          loadingLabel={
            copyFrom ? "Reading the definition to copy" : "Reading definition"
          }
          forbiddenCapability="catalog administration"
        >
          {metadata.data ? renderForm(metadata.data) : null}
        </AsyncBoundary>
      )}

      {!editing && !copyFrom ? (
        <p className="muted-block">
          Drafts live only in this component. Navigation and browser unload warn before
          discarding unsaved work; no draft is written to browser storage, the URL or
          the console.
        </p>
      ) : null}

      {metadata.data && !editing ? (
        <p className="muted-block">
          Copying {metadata.data.title} creates a new private, inactive definition in
          the {scope === "catalog" ? "catalog" : "personal"} scope. Identity, owner,
          artwork and source mappings are not reused.
        </p>
      ) : null}
    </div>
  );
}
