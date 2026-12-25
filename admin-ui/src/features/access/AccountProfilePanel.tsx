import { useEffect, useState } from "react";
import { TextInput } from "@mantine/core";
import {
  IconCheck,
  IconPhoto,
  IconTrash,
  IconUpload,
  IconUserEdit,
} from "@tabler/icons-react";
import {
  deleteAdminAccountAvatar,
  getAdminAccountAvatar,
  updateAdminAccount,
  uploadAdminAccountAvatar,
} from "../../api/endpoints";
import type { AdminAccount } from "../../api/types";
import { ApiError } from "../../api/errors";
import { useMutation } from "../../shared/useMutation";
import { useMaxArtworkBytes } from "../../shared/artworkLimit";
import { formatBinaryBytes } from "../../shared/format";
import { toInlineImage } from "../../shared/inlineImage";
import { useToast } from "../../design-system/Toast";
import { Panel, Notice, KeyValueList } from "../../design-system/layout";
import { MutationError } from "../../design-system/AsyncBoundary";
import { Button } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";

/** Edit an account's display name. The server remains the authorization boundary
 * and enforces the active-account duplicate rule. */
export function AccountProfilePanel({
  account,
  disabledReason,
  onSaved,
}: {
  account: AdminAccount;
  disabledReason?: string;
  onSaved: () => void;
}) {
  const [displayName, setDisplayName] = useState(account.displayName);
  const [attempted, setAttempted] = useState(false);
  const mutation = useMutation((value: string) =>
    updateAdminAccount(account.id, value),
  );
  const { notify } = useToast();
  const invalid = displayName.trim().length === 0;

  return (
    <Panel title="Profile" icon={<IconUserEdit size={17} />}>
      {disabledReason ? (
        <Notice tone="warning" title="Profile editing is not available">
          {disabledReason}
        </Notice>
      ) : null}
      <div className="form-grid">
        <div className="field">
          <label htmlFor="account-display-name">
            Display name <span className="field-required">*</span>
          </label>
          <TextInput
            id="account-display-name"
            value={displayName}
            onChange={(event) => setDisplayName(event.currentTarget.value)}
            maxLength={200}
            aria-required="true"
            aria-invalid={attempted && invalid ? true : undefined}
            disabled={Boolean(disabledReason) || mutation.pending}
          />
          <small>1–200 characters. The server enforces unique active names.</small>
        </div>
      </div>
      {mutation.error ? (
        <MutationError error={mutation.error} onReRead={onSaved} />
      ) : null}
      <div className="button-row">
        <Button
          variant="primary"
          icon={<IconCheck size={15} />}
          pending={mutation.pending}
          disabled={Boolean(disabledReason) || displayName === account.displayName}
          onClick={async () => {
            setAttempted(true);
            if (invalid) return;
            const result = await mutation.run(displayName.trim());
            if (result) {
              setAttempted(false);
              notify({ tone: "success", title: "Profile updated" });
              onSaved();
            }
          }}
        >
          Save profile
        </Button>
      </div>
    </Panel>
  );
}

/** Upload, preview or remove the account's custom avatar. */
export function AccountAvatarPanel({
  account,
  disabledReason,
  onChanged,
}: {
  account: AdminAccount;
  disabledReason?: string;
  onChanged: () => void;
}) {
  const [avatar, setAvatar] = useState<{ key: string; src: string } | null>(null);
  const [avatarError, setAvatarError] = useState<string | null>(null);
  const [file, setFile] = useState<File | null>(null);
  const [fileError, setFileError] = useState<string | null>(null);
  const [inputKey, setInputKey] = useState(0);
  const [confirmingDelete, setConfirmingDelete] = useState(false);
  const { notify } = useToast();
  const maxArtworkBytes = useMaxArtworkBytes();
  const maxArtworkLabel =
    maxArtworkBytes === null ? null : formatBinaryBytes(maxArtworkBytes);
  const avatarRevision = account.avatarRevision ?? null;

  const key = `${account.id}:${avatarRevision ?? 0}`;

  useEffect(() => {
    if (avatarRevision === null) return;
    let cancelled = false;
    getAdminAccountAvatar(account.id)
      .then((blob) => toInlineImage(blob))
      .then((src) => {
        if (!cancelled) {
          setAvatar({ key, src });
          setAvatarError(null);
        }
      })
      .catch((caught) => {
        if (cancelled || (caught instanceof ApiError && caught.kind === "aborted"))
          return;
        setAvatar(null);
        setAvatarError("The custom avatar could not be loaded.");
      });
    return () => {
      cancelled = true;
    };
  }, [account.id, avatarRevision, key]);

  const upload = useMutation((input: { blob: Blob; type: string }) =>
    uploadAdminAccountAvatar(account.id, input.blob, input.type),
  );
  const remove = useMutation(() => deleteAdminAccountAvatar(account.id));

  const disabled = Boolean(disabledReason) || upload.pending || remove.pending;
  const showing = avatarRevision !== null && avatar?.key === key;

  return (
    <Panel title="Avatar" icon={<IconPhoto size={17} />}>
      {disabledReason ? (
        <Notice tone="warning" title="Avatar editing is not available">
          {disabledReason}
        </Notice>
      ) : null}
      <KeyValueList
        items={[
          {
            term: "Custom avatar",
            value:
              avatarRevision !== null
                ? `Revision ${avatarRevision}`
                : "None (placeholder shown)",
          },
          {
            term: "Updated",
            value: avatarRevision !== null ? "Stored with this revision" : "—",
          },
        ]}
      />
      <div
        style={{ display: "flex", alignItems: "center", gap: 12, margin: "12px 0" }}
        aria-live="polite"
      >
        {showing ? (
          <img
            src={avatar.src}
            alt={`Avatar for ${account.displayName}`}
            width={96}
            height={96}
            style={{ width: 96, height: 96, borderRadius: 12, objectFit: "cover" }}
          />
        ) : (
          <div
            aria-hidden="true"
            style={{
              width: 96,
              height: 96,
              borderRadius: 12,
              display: "grid",
              placeItems: "center",
              background: "var(--neutral-bg)",
              color: "var(--muted)",
              fontSize: 34,
              fontWeight: 700,
            }}
          >
            {account.displayName.slice(0, 1).toUpperCase()}
          </div>
        )}
        {avatarRevision !== null && avatarError ? (
          <p className="muted-block">{avatarError}</p>
        ) : null}
      </div>
      <div className="field">
        <label htmlFor="account-avatar-file">Image file</label>
        <input
          key={inputKey}
          id="account-avatar-file"
          type="file"
          accept="image/jpeg,image/png,image/webp"
          disabled={disabled}
          onChange={(event) => {
            setFileError(null);
            const selected = event.currentTarget.files?.[0] ?? null;
            if (!selected) {
              setFile(null);
              return;
            }
            if (
              selected.type !== "image/jpeg" &&
              selected.type !== "image/png" &&
              selected.type !== "image/webp"
            ) {
              setFileError("Only JPEG, PNG and WebP images are accepted.");
              setFile(null);
              return;
            }
            if (selected.size === 0) {
              setFileError("The file must not be empty.");
              setFile(null);
              return;
            }
            if (maxArtworkBytes !== null && selected.size > maxArtworkBytes) {
              setFileError(`The file must be between 1 byte and ${maxArtworkLabel}.`);
              setFile(null);
              return;
            }
            setFile(selected);
          }}
        />
        <small>
          JPEG, PNG or WebP
          {maxArtworkLabel
            ? `, 1 byte–${maxArtworkLabel}`
            : ", within the server's configured maximum"}
          . Uploading replaces the current avatar.
        </small>
      </div>
      {fileError ? (
        <Notice tone="danger" title="File rejected">
          {fileError}
        </Notice>
      ) : null}
      {upload.error ? (
        <MutationError error={upload.error} onReRead={onChanged} />
      ) : null}
      {remove.error ? (
        <MutationError error={remove.error} onReRead={onChanged} />
      ) : null}
      <div className="button-row">
        <Button
          variant="primary"
          icon={<IconUpload size={15} />}
          pending={upload.pending}
          disabled={!file || disabled}
          onClick={async () => {
            if (!file) return;
            const result = await upload.run({
              blob: file,
              type:
                file.type === "image/png"
                  ? "image/png"
                  : file.type === "image/webp"
                    ? "image/webp"
                    : "image/jpeg",
            });
            if (result) {
              setFile(null);
              setInputKey((value) => value + 1);
              notify({
                tone: "success",
                title: "Avatar uploaded",
                message: `Revision ${result.revision}.`,
              });
              onChanged();
            }
          }}
        >
          Upload avatar
        </Button>
        <Button
          variant="danger"
          icon={<IconTrash size={15} />}
          pending={remove.pending}
          disabled={avatarRevision === null || disabled}
          onClick={() => setConfirmingDelete(true)}
        >
          Remove avatar
        </Button>
      </div>
      <ConfirmDialog
        opened={confirmingDelete}
        title="Remove custom avatar"
        intro="The account returns to the placeholder avatar. This removes the stored image and its delivery derivatives."
        entity={{
          label: "Account",
          value: account.id,
          detail: account.displayName,
        }}
        consequence="The account is not disabled and no other profile data changes."
        confirmLabel="Remove avatar"
        destructive
        requirePhrase="REMOVE"
        pending={remove.pending}
        error={remove.error}
        onCancel={() => setConfirmingDelete(false)}
        onConfirm={async () => {
          const result = await remove.run();
          if (result !== null) {
            notify({ tone: "success", title: "Avatar removed" });
            setConfirmingDelete(false);
            onChanged();
          }
        }}
        onResolveConflict={() => {
          onChanged();
          setConfirmingDelete(false);
        }}
      />
    </Panel>
  );
}
