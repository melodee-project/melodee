import { useState } from "react";
import { IconHeart } from "@tabler/icons-react";
import {
  clearArtistRating,
  clearReleaseRating,
  getArtistListenerState,
  getReleaseListenerState,
  removeArtistFavorite,
  removeReleaseFavorite,
  setArtistFavorite,
  setArtistRating,
  setReleaseFavorite,
  setReleaseRating,
} from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useToast } from "../../design-system/Toast";
import { Button } from "../../design-system/Button";
import { Panel } from "../../design-system/layout";

type EntityKind = "artist" | "release";

/**
 * Current-account heart and 1-5 rating for one canonical Artist or Release.
 *
 * The API scopes the facts to the authenticated account; this panel never sends
 * an account id. Mutations are idempotent and the state is re-read after each
 * successful change so a stale view cannot claim a value the server rejected.
 */
export function EntityListenerPanel({
  kind,
  id,
  compact = false,
}: {
  kind: EntityKind;
  id: string;
  compact?: boolean;
}) {
  const state = useApiResource(
    (signal) =>
      kind === "artist"
        ? getArtistListenerState(id, signal)
        : getReleaseListenerState(id, signal),
    `${kind}-listener:${id}`,
  );
  const [ratingBusy, setRatingBusy] = useState(false);
  const { notify } = useToast();

  const favorite = useMutation(async () => {
    if (!state.data) return false;
    if (state.data.favorite) {
      if (kind === "artist") await removeArtistFavorite(id);
      else await removeReleaseFavorite(id);
    } else if (kind === "artist") {
      await setArtistFavorite(id);
    } else {
      await setReleaseFavorite(id);
    }
    return true;
  });

  const changeRating = async (value: string) => {
    if (ratingBusy) return;
    setRatingBusy(true);
    try {
      if (value === "") {
        if (kind === "artist") await clearArtistRating(id);
        else await clearReleaseRating(id);
      } else {
        const rating = Number(value);
        if (kind === "artist") await setArtistRating(id, rating);
        else await setReleaseRating(id, rating);
      }
      state.reload();
      notify({
        tone: "success",
        title: value === "" ? "Rating cleared" : "Rating saved",
        message: "The listener state is scoped to the current account.",
      });
    } catch {
      notify({
        tone: "danger",
        title: "Rating not saved",
        message: "The server rejected the change. Reload and retry.",
      });
    } finally {
      setRatingBusy(false);
    }
  };

  const heartButton = (
    <Button
      variant={state.data?.favorite ? "primary" : "secondary"}
      icon={<IconHeart size={15} />}
      pending={favorite.pending}
      disabled={state.status !== "ready"}
      onClick={async () => {
        const wasFavorite = state.data?.favorite === true;
        const result = await favorite.run();
        if (result) {
          state.reload();
          notify({
            tone: "success",
            title: wasFavorite ? "Heart removed" : "Heart saved",
            message: "The listener state is scoped to the current account.",
          });
        }
      }}
    >
      {state.data?.favorite ? "Hearted" : "Heart"}
    </Button>
  );

  const ratingSelect = (
    <select
      id={`${kind}-rating-${id}`}
      value={state.data?.rating ?? ""}
      disabled={state.status !== "ready" || ratingBusy}
      onChange={(event) => {
        void changeRating(event.target.value);
      }}
    >
      <option value="">Unrated</option>
      {[1, 2, 3, 4, 5].map((value) => (
        <option key={value} value={value}>
          {value}
        </option>
      ))}
    </select>
  );

  const heartError = favorite.error ? (
    <p className="muted small" role="alert">
      The heart change was not accepted. Reload and retry.
    </p>
  ) : null;

  if (compact) {
    return (
      <Panel title="Listener state" icon={<IconHeart size={17} />}>
        <div className="listener-grid">
          <div className="listener-field">
            <span className="listener-label">Heart</span>
            {heartButton}
          </div>
          <div className="listener-field">
            <label htmlFor={`${kind}-rating-${id}`}>Rating</label>
            {ratingSelect}
          </div>
        </div>
        {heartError}
        <p className="listener-note">Scoped to the current account only.</p>
      </Panel>
    );
  }

  return (
    <Panel title="Listener state" icon={<IconHeart size={17} />}>
      <div className="row-between">
        <div>
          <strong>Heart</strong>
          <div className="muted small">
            {state.data?.favorite
              ? "The current account has hearted this " + kind + "."
              : "The current account has not hearted this " + kind + "."}
          </div>
        </div>
        {heartButton}
      </div>
      {heartError}
      <div className="field">
        <label htmlFor={`${kind}-rating-${id}`}>Rating</label>
        {ratingSelect}
        <small className="muted">1 (lowest) to 5 (highest).</small>
      </div>
    </Panel>
  );
}
