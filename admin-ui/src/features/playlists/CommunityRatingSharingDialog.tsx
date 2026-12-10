import { useEffect, useRef, useState } from "react";
import { Modal } from "@mantine/core";
import { IconInfoCircle, IconShieldCheck } from "@tabler/icons-react";
import { ApiError, isAborted, isConflict } from "../../api/errors";
import {
  getCommunityPlaylistSharing,
  setCommunityPlaylistSharing,
} from "../../api/endpoints";
import type { CommunitySharing } from "../../api/types";
import { Button } from "../../design-system/Button";
import { Notice } from "../../design-system/layout";
import { MutationError } from "../../design-system/AsyncBoundary";
import { formatDateTime } from "../../shared/format";

/**
 * Current-account rating-sharing consent. The control starts unchecked while
 * the authoritative value loads; it never preselects consent from an import,
 * and every write is guarded by the resource revision.
 */
export function CommunityRatingSharingDialog({
  opened,
  onClose,
}: {
  opened: boolean;
  onClose: () => void;
}) {
  const [sharing, setSharing] = useState<CommunitySharing | null>(null);
  const [checked, setChecked] = useState(false);
  const [loading, setLoading] = useState(false);
  const [loadError, setLoadError] = useState<ApiError | null>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<ApiError | null>(null);
  const [saved, setSaved] = useState<CommunitySharing | null>(null);
  const controllerRef = useRef<AbortController | null>(null);
  const reloadToken = useRef(0);
  const [previousOpened, setPreviousOpened] = useState(false);

  if (previousOpened !== opened) {
    setPreviousOpened(opened);
    if (opened) {
      setChecked(false);
      setSharing(null);
      setSaved(null);
      setError(null);
      setLoading(true);
      setLoadError(null);
    }
  }

  const load = () => {
    controllerRef.current?.abort();
    const controller = new AbortController();
    controllerRef.current = controller;
    const token = ++reloadToken.current;
    void getCommunityPlaylistSharing(controller.signal)
      .then((value) => {
        if (token !== reloadToken.current || controller.signal.aborted) return;
        setSharing(value);
        setChecked(value.shareRatingsWithCommunity);
        setLoading(false);
      })
      .catch((caught) => {
        if (token !== reloadToken.current || isAborted(caught)) return;
        setLoadError(
          caught instanceof ApiError
            ? caught
            : new ApiError({ kind: "contract", status: 0, code: "unexpected_error" }),
        );
        setLoading(false);
      });
  };

  useEffect(() => {
    if (!opened) {
      controllerRef.current?.abort();
      return;
    }
    load();
    return () => controllerRef.current?.abort();
  }, [opened]);

  const save = async () => {
    if (!sharing || pending) return;
    setPending(true);
    setError(null);
    try {
      const value = await setCommunityPlaylistSharing(checked, sharing.revision);
      setSharing(value);
      setSaved(value);
      setChecked(value.shareRatingsWithCommunity);
    } catch (caught) {
      if (isAborted(caught)) return;
      setError(
        caught instanceof ApiError
          ? caught
          : new ApiError({ kind: "contract", status: 0, code: "unexpected_error" }),
      );
    } finally {
      setPending(false);
    }
  };

  const withdrawing = sharing?.shareRatingsWithCommunity === true && !checked;

  return (
    <Modal
      opened={opened}
      onClose={pending ? () => undefined : onClose}
      title={<span className="dialog-title">My rating sharing</span>}
      size="lg"
      closeOnClickOutside={!pending}
      closeOnEscape={!pending}
      withCloseButton={!pending}
      closeButtonProps={{ "aria-label": "Close rating-sharing dialog" }}
    >
      <div className="stack-sm">
        <Notice
          tone="info"
          icon={<IconInfoCircle size={16} />}
          title="Community ratings"
        >
          <p>
            Opting in lets &quot;community rated&quot; predicates know that a Track has
            at least one rating. Melodee does not expose your identity, your rating
            value or how many ratings exist. This consent is separate from any playlist
            import and is never enabled automatically by importing a definition.
          </p>
        </Notice>

        {loadError ? (
          <MutationError error={loadError} onReRead={load} />
        ) : loading || !sharing ? (
          <p role="status" aria-live="polite" className="muted-block">
            Reading your current consent…
          </p>
        ) : (
          <>
            <fieldset className="field">
              <legend>Rating-sharing consent</legend>
              <label>
                <input
                  type="checkbox"
                  checked={checked}
                  onChange={(event) => {
                    setChecked(event.currentTarget.checked);
                    setSaved(null);
                    setError(null);
                  }}
                  aria-describedby="rating-sharing-help"
                />
                Share whether Tracks have ratings with the community
              </label>
              <small id="rating-sharing-help">
                Current value:{" "}
                {sharing.shareRatingsWithCommunity ? "shared" : "not shared"} · revision{" "}
                {sharing.revision} · updated {formatDateTime(sharing.updatedAtMillis)}
              </small>
            </fieldset>

            {withdrawing ? (
              <Notice tone="warning" title="Withdrawal changes community results">
                <p>
                  Withdrawing removes your rating existence from the opt-in population.
                  Community evaluations may change immediately and previously displayed
                  results may be invalidated. Your own ratings and personal playlists
                  are not deleted.
                </p>
              </Notice>
            ) : null}

            {saved ? (
              <Notice tone="success" title="Consent saved">
                <p>
                  {saved.shareRatingsWithCommunity
                    ? "Rating existence is now shared. Community results may change."
                    : "Rating existence is no longer shared. Community results may change."}{" "}
                  Revision {saved.revision}.
                </p>
              </Notice>
            ) : null}

            {error ? (
              <MutationError
                error={error}
                onReRead={
                  isConflict(error)
                    ? () => {
                        setLoading(true);
                        setLoadError(null);
                        load();
                      }
                    : undefined
                }
              />
            ) : null}

            {isConflict(error) ? (
              <p className="muted-block">
                Your consent changed elsewhere. Re-read the current value before saving;
                this dialog does not overwrite a newer revision.
              </p>
            ) : null}
          </>
        )}

        <div className="dialog-actions">
          <Button onClick={onClose} disabled={pending} data-autofocus>
            Close
          </Button>
          <Button
            variant="primary"
            icon={<IconShieldCheck size={15} />}
            pending={pending}
            disabled={!sharing || loading}
            onClick={() => void save()}
          >
            Save consent
          </Button>
        </div>
        <p className="muted-block">
          Only your own account can be changed here; the server derives the subject from
          the authenticated session.
        </p>
      </div>
    </Modal>
  );
}
