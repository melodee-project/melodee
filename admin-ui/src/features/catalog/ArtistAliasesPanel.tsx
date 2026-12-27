import { useState } from "react";
import { Select, TextInput } from "@mantine/core";
import { IconCheck, IconEdit, IconPlus, IconTrash, IconX } from "@tabler/icons-react";
import {
  createArtistAlias,
  deleteArtistAlias,
  listArtistAliases,
  updateArtistAlias,
} from "../../api/endpoints";
import type { AdminArtistAlias } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { Panel } from "../../design-system/layout";
import { Button } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import { AsyncBoundary, MutationError } from "../../design-system/AsyncBoundary";
import { useToast } from "../../design-system/Toast";

const ALIAS_SCOPES = [
  "editorial",
  "historical",
  "canonical",
  "ingestion",
  "musicbrainz",
  "curation",
];

const PAGE_SIZE = 100;

type AliasFormInput = {
  id?: string;
  name: string;
  scope: string;
};

export function ArtistAliasesPanel({
  artistId,
  denied,
  onChanged,
}: {
  artistId: string;
  denied: boolean;
  onChanged: () => void;
}) {
  const list = useApiResource(
    (signal) => listArtistAliases(artistId, PAGE_SIZE, null, signal),
    `artist-aliases:${artistId}`,
    { enabled: !denied },
  );
  const [extra, setExtra] = useState<AdminArtistAlias[]>([]);
  const [cursor, setCursor] = useState<string | null | undefined>(undefined);
  const [loadingMore, setLoadingMore] = useState(false);
  const [moreError, setMoreError] = useState<string | null>(null);
  const [editing, setEditing] = useState<AdminArtistAlias | null>(null);
  const [name, setName] = useState("");
  const [scope, setScope] = useState("editorial");
  const [attempted, setAttempted] = useState(false);
  const [deleting, setDeleting] = useState<AdminArtistAlias | null>(null);
  const save = useMutation(async (input: AliasFormInput): Promise<boolean> => {
    if (input.id) {
      await updateArtistAlias(artistId, input.id, input.name, input.scope);
    } else {
      await createArtistAlias(artistId, input.name, input.scope);
    }
    return true;
  });
  const remove = useMutation((aliasId: string) => deleteArtistAlias(artistId, aliasId));
  const { notify } = useToast();

  const aliases = [...(list.data?.items ?? []), ...extra];
  const nextCursor = cursor === undefined ? list.data?.nextCursor : cursor;
  const nameInvalid = name.trim().length === 0;
  const scopeInvalid = scope.trim().length === 0;
  const scopeOptions = ALIAS_SCOPES.includes(scope)
    ? ALIAS_SCOPES
    : [scope, ...ALIAS_SCOPES];

  function refresh() {
    setExtra([]);
    setCursor(undefined);
    list.reload();
    onChanged();
  }

  async function loadMore() {
    if (!nextCursor) return;
    setLoadingMore(true);
    setMoreError(null);
    try {
      const page = await listArtistAliases(artistId, PAGE_SIZE, nextCursor);
      setExtra((current) => [...current, ...page.items]);
      setCursor(page.nextCursor ?? null);
    } catch (error) {
      setMoreError(
        error instanceof Error ? error.message : "More aliases failed to load",
      );
    } finally {
      setLoadingMore(false);
    }
  }

  async function saveAlias() {
    setAttempted(true);
    if (nameInvalid || scopeInvalid) return;
    const result = await save.run({
      id: editing?.id,
      name: name.trim(),
      scope: scope.trim(),
    });
    if (result !== null) {
      notify({
        tone: "success",
        title: editing ? "Artist alias updated" : "Artist alias created",
        message: editing
          ? "The server updated the Artist alias."
          : "The server accepted the alias.",
      });
      setEditing(null);
      setName("");
      setScope("editorial");
      setAttempted(false);
      refresh();
    }
  }

  if (denied) {
    return (
      <Panel title="Aliases" icon={<IconPlus size={17} />}>
        <p className="muted-block">
          Managing Artist aliases requires the server-issued admin_catalog capability.
        </p>
      </Panel>
    );
  }

  return (
    <>
      <Panel title="Aliases" icon={<IconPlus size={17} />}>
        <p>
          Alternate names let this Artist appear in search and Curation matching without
          changing their canonical name.
        </p>
        <AsyncBoundary
          status={list.status}
          error={list.error}
          data={list.data}
          onRetry={list.reload}
          loadingLabel="Loading Artist aliases"
          stale={list.stale}
          updatedAt={list.updatedAt}
        >
          <div className="stack-sm">
            {aliases.length === 0 ? (
              <p className="muted-block">No aliases are stored for this Artist.</p>
            ) : (
              aliases.map((alias) => (
                <div className="row-between" key={alias.id}>
                  <span>
                    <strong>{alias.name}</strong>{" "}
                    <span className="muted small">{alias.scope}</span>
                  </span>
                  <span className="button-row">
                    <Button
                      compact
                      icon={<IconEdit size={14} />}
                      onClick={() => {
                        setEditing(alias);
                        setName(alias.name);
                        setScope(alias.scope);
                        setAttempted(false);
                        save.reset();
                      }}
                    >
                      Edit
                    </Button>
                    <Button
                      compact
                      variant="danger"
                      icon={<IconTrash size={14} />}
                      onClick={() => setDeleting(alias)}
                    >
                      Remove
                    </Button>
                  </span>
                </div>
              ))
            )}
            {moreError ? (
              <p className="form-note" role="alert">
                More aliases failed to load: {moreError}
              </p>
            ) : null}
            {nextCursor ? (
              <Button pending={loadingMore} onClick={() => void loadMore()}>
                Load more aliases
              </Button>
            ) : null}
          </div>
        </AsyncBoundary>
        <div className="stack-sm" style={{ marginTop: 16 }}>
          <h3>{editing ? "Edit alias" : "Add alias"}</h3>
          {editing ? (
            <p className="muted-block">
              Editing <strong>{editing.name}</strong> in scope {editing.scope}. The
              Artist revision is not changed.
            </p>
          ) : null}
          <div className="form-grid">
            <div className="field">
              <label htmlFor="artist-alias-name">
                Alias name <span className="field-required">*</span>
              </label>
              <TextInput
                id="artist-alias-name"
                value={name}
                onChange={(event) => setName(event.currentTarget.value)}
                maxLength={1000}
                aria-required="true"
                aria-invalid={attempted && nameInvalid ? true : undefined}
              />
            </div>
            <div className="field">
              <label htmlFor="artist-alias-scope">
                Scope <span className="field-required">*</span>
              </label>
              <Select
                id="artist-alias-scope"
                data={scopeOptions}
                value={scope}
                onChange={(value) => setScope(value ?? "editorial")}
                allowDeselect={false}
                aria-required="true"
                aria-invalid={attempted && scopeInvalid ? true : undefined}
              />
              <small>Search uses only explicitly searchable alias scopes.</small>
            </div>
          </div>
          {save.error ? (
            <MutationError error={save.error} onReRead={list.reload} />
          ) : null}
          <div className="button-row">
            <Button
              variant="primary"
              icon={editing ? <IconCheck size={15} /> : <IconPlus size={15} />}
              pending={save.pending}
              onClick={() => void saveAlias()}
            >
              {editing ? "Save alias" : "Add alias"}
            </Button>
            {editing ? (
              <Button
                icon={<IconX size={15} />}
                onClick={() => {
                  setEditing(null);
                  setName("");
                  setScope("editorial");
                  setAttempted(false);
                  save.reset();
                }}
              >
                Cancel edit
              </Button>
            ) : null}
          </div>
        </div>
      </Panel>
      <ConfirmDialog
        opened={deleting !== null}
        title="Remove Artist alias"
        intro="Search will stop finding the Artist through this alias."
        entity={{
          label: "Alias",
          value: deleting?.name ?? "",
          detail: deleting?.scope,
        }}
        consequence="The canonical Artist name and all other aliases are unchanged."
        confirmLabel="Remove alias"
        destructive
        pending={remove.pending}
        error={remove.error}
        onCancel={() => {
          setDeleting(null);
          remove.reset();
        }}
        onConfirm={async () => {
          if (!deleting) return;
          const result = await remove.run(deleting.id);
          if (result !== null) {
            notify({
              tone: "success",
              title: "Artist alias removed",
              message: "The server no longer stores this alias.",
            });
            setDeleting(null);
            refresh();
          }
        }}
      />
    </>
  );
}
