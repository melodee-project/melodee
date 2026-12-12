import { useState } from "react";
import { Select, TextInput } from "@mantine/core";
import { IconLock, IconLockOpen, IconPlus } from "@tabler/icons-react";
import type { Lock } from "../../api/types";
import { useMutation } from "../../shared/useMutation";
import { useToast } from "../../design-system/Toast";
import { Panel, Notice, StatusPill } from "../../design-system/layout";
import { MutationError, EmptyState } from "../../design-system/AsyncBoundary";
import { Button } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import { humanizeToken } from "../../shared/format";

export type LockEntityKind = "track" | "release" | "artist";

export const LOCK_FIELDS: Record<LockEntityKind, readonly string[]> = {
  track: ["title", "track_artist_credits", "sort_title", "comment", "bpm"],
  release: ["title", "original_year", "main_artist", "classification"],
  artist: ["display_name", "kind"],
};

export const LOCK_SUBJECT: Record<LockEntityKind, string> = {
  track: "Track",
  release: "Release",
  artist: "Artist",
};

export type LockManagerProps = {
  entityKind: LockEntityKind;
  entityId: string;
  locks: Lock[];
  assetLocked?: boolean;
  onSet: (field: string, value: string, reason: string) => Promise<void>;
  onRelease: (field: string) => Promise<void>;
  onLockAsset?: (reason: string) => Promise<void>;
  onReleaseAsset?: () => Promise<void>;
  onChanged: () => void;
  disabledReason?: string;
};

export function LockManager({
  entityKind,
  entityId,
  locks,
  assetLocked,
  onSet,
  onRelease,
  onLockAsset,
  onReleaseAsset,
  onChanged,
  disabledReason,
}: LockManagerProps) {
  const { notify } = useToast();
  const fields = LOCK_FIELDS[entityKind];
  const [field, setField] = useState<string | null>(fields[0] ?? null);
  const [value, setValue] = useState("");
  const [reason, setReason] = useState("");
  const [attempted, setAttempted] = useState(false);
  const [releaseField, setReleaseField] = useState<string | null>(null);
  const [assetAction, setAssetAction] = useState<"lock" | "release" | null>(null);

  const createMutation = useMutation(
    (input: { field: string; value: string; reason: string }) =>
      onSet(input.field, input.value, input.reason),
  );
  const releaseMutation = useMutation((target: string) => onRelease(target));
  const lockAssetMutation = useMutation(
    (reason: string) => onLockAsset?.(reason) ?? Promise.resolve(),
  );
  const releaseAssetMutation = useMutation(
    () => onReleaseAsset?.() ?? Promise.resolve(),
  );
  const assetMutation =
    assetAction === "release" ? releaseAssetMutation : lockAssetMutation;

  const invalid = !field || value.trim().length === 0 || reason.trim().length < 3;

  return (
    <div className="stack">
      <Panel
        title="Active field locks"
        icon={<IconLock size={17} />}
        actions={<span className="muted small">{locks.length} active</span>}
        flush
      >
        {locks.length === 0 ? (
          <EmptyState title="No field locks">
            Automation may overwrite the fields of this {LOCK_SUBJECT[entityKind]} until
            a lock is created. A lock protects an explicit value, not the whole record.
          </EmptyState>
        ) : (
          <div className="table-scroll">
            <table>
              <caption>
                Active {LOCK_SUBJECT[entityKind].toLowerCase()} field locks
              </caption>
              <thead>
                <tr>
                  <th scope="col">Field</th>
                  <th scope="col">Protected value</th>
                  <th scope="col">Actor</th>
                  <th scope="col">Reason</th>
                  <th scope="col">
                    <span className="visually-hidden">Actions</span>
                  </th>
                </tr>
              </thead>
              <tbody>
                {locks.map((lock) => (
                  <tr key={lock.field}>
                    <td>
                      <span className="row-strong">{humanizeToken(lock.field)}</span>
                      <span className="cell-sub mono">{lock.field}</span>
                    </td>
                    <td className="selectable">{lock.value}</td>
                    <td className="mono">{lock.actor}</td>
                    <td>{lock.reason}</td>
                    <td className="row-actions">
                      <Button
                        compact
                        icon={<IconLockOpen size={14} />}
                        aria-label={`Release ${lock.field} lock`}
                        onClick={() => setReleaseField(lock.field)}
                      >
                        Release
                      </Button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </Panel>

      {entityKind === "track" ? (
        <Panel title="Asset lock" icon={<IconLock size={17} />}>
          <p className="muted-block">
            An asset lock prevents automated preferred-media changes while explicit
            editorial selection remains available. Current state:{" "}
            <StatusPill
              tone={assetLocked ? "warning" : "neutral"}
              label={assetLocked ? "Locked" : "Not locked"}
            />
          </p>
          <div className="button-row" style={{ marginTop: 10 }}>
            {assetLocked ? (
              <Button
                onClick={() => setAssetAction("release")}
                disabled={Boolean(disabledReason)}
              >
                Release asset lock
              </Button>
            ) : (
              <Button
                onClick={() => setAssetAction("lock")}
                disabled={Boolean(disabledReason)}
                icon={<IconLock size={15} />}
              >
                Lock preferred asset
              </Button>
            )}
          </div>
          {assetMutation.error ? (
            <MutationError error={assetMutation.error} onReRead={onChanged} />
          ) : null}
        </Panel>
      ) : null}

      <Panel
        title={`Add a ${LOCK_SUBJECT[entityKind].toLowerCase()} field lock`}
        icon={<IconPlus size={17} />}
      >
        {disabledReason ? (
          <Notice tone="warning" title="Lock changes are unavailable">
            {disabledReason}
          </Notice>
        ) : null}
        <div className="form-grid">
          <div className="field">
            <label htmlFor="lock-field">Supported field</label>
            <Select
              id="lock-field"
              data={fields.map((item) => ({ value: item, label: humanizeToken(item) }))}
              value={field}
              onChange={setField}
              disabled={Boolean(disabledReason)}
              allowDeselect={false}
            />
            <small>
              Only the server-supported field names for a{" "}
              {LOCK_SUBJECT[entityKind].toLowerCase()} are offered: {fields.join(", ")}.
            </small>
          </div>
          <div className="field">
            <label htmlFor="lock-value">
              Protected value <span className="field-required">*</span>
            </label>
            <TextInput
              id="lock-value"
              value={value}
              onChange={(event) => setValue(event.currentTarget.value)}
              disabled={Boolean(disabledReason)}
              aria-required="true"
              aria-invalid={attempted && value.trim().length === 0 ? true : undefined}
            />
          </div>
          <div className="field" style={{ gridColumn: "1 / -1" }}>
            <label htmlFor="lock-reason">
              Reason <span className="field-required">*</span>
            </label>
            <TextInput
              id="lock-reason"
              value={reason}
              onChange={(event) => setReason(event.currentTarget.value)}
              disabled={Boolean(disabledReason)}
              maxLength={500}
              aria-required="true"
              aria-invalid={attempted && reason.trim().length < 3 ? true : undefined}
            />
            <small>Recorded in the server audit event; 3–500 characters.</small>
          </div>
        </div>
        {createMutation.error ? (
          <MutationError error={createMutation.error} onReRead={onChanged} />
        ) : null}
        <div className="form-actions">
          <Button
            variant="primary"
            icon={<IconPlus size={15} />}
            pending={createMutation.pending}
            disabled={Boolean(disabledReason)}
            onClick={async () => {
              setAttempted(true);
              if (invalid || !field) return;
              const result = await createMutation.run({
                field,
                value: value.trim(),
                reason: reason.trim(),
              });
              if (result !== null) {
                notify({
                  tone: "success",
                  title: "Field lock set",
                  message: "The server confirmed the lock.",
                });
                setValue("");
                setReason("");
                setAttempted(false);
                onChanged();
              }
            }}
          >
            Set lock
          </Button>
        </div>
        <p className="form-note mono-block" style={{ marginTop: 12 }}>
          {LOCK_SUBJECT[entityKind]} id: {entityId}
        </p>
      </Panel>

      <ConfirmDialog
        opened={releaseField !== null}
        title="Release this field lock"
        intro="Releasing a lock allows later automated reconciliation to change the field. The current value is not modified by this action."
        entity={{ label: "Field", value: releaseField ?? "" }}
        confirmLabel="Release lock"
        destructive
        pending={releaseMutation.pending}
        error={releaseMutation.error}
        onCancel={() => {
          setReleaseField(null);
          releaseMutation.reset();
        }}
        onConfirm={async () => {
          if (!releaseField) return;
          const result = await releaseMutation.run(releaseField);
          if (result !== null) {
            notify({ tone: "success", title: "Field lock released" });
            setReleaseField(null);
            onChanged();
          }
        }}
        onResolveConflict={onChanged}
      />

      <ConfirmDialog
        opened={assetAction !== null}
        title={
          assetAction === "release"
            ? "Release the asset lock"
            : "Lock the preferred asset"
        }
        intro={
          assetAction === "release"
            ? "Releasing the asset lock permits later automated preferred-media decisions. It does not change the current preferred asset."
            : "An asset lock protects the preferred-media decision from automatic changes. Explicit editorial changes remain possible."
        }
        entity={{ label: "Track", value: entityId }}
        requireReason={assetAction === "lock"}
        confirmLabel={
          assetAction === "release" ? "Release asset lock" : "Lock preferred asset"
        }
        destructive={assetAction === "release"}
        pending={assetMutation.pending}
        error={assetMutation.error}
        onCancel={() => {
          setAssetAction(null);
          assetMutation.reset();
        }}
        onConfirm={async ({ reason }) => {
          if (!assetAction) return;
          const result =
            assetAction === "release"
              ? await releaseAssetMutation.run()
              : await lockAssetMutation.run(reason);
          if (result !== null) {
            notify({
              tone: "success",
              title:
                assetAction === "release" ? "Asset lock released" : "Asset lock set",
            });
            setAssetAction(null);
            onChanged();
          }
        }}
        onResolveConflict={onChanged}
      />
    </div>
  );
}
