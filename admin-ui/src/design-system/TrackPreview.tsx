import { useEffect, useMemo, useRef, useState } from "react";
import {
  IconPlayerPause,
  IconPlayerPlay,
  IconVolume,
  IconVolumeOff,
} from "@tabler/icons-react";
import { humanizeToken } from "../shared/format";

function formatSeconds(value: number | null): string {
  if (value === null || !Number.isFinite(value) || value < 0) return "--:--";
  const total = Math.floor(value);
  const minutes = Math.floor(total / 60);
  const seconds = total % 60;
  return `${minutes}:${String(seconds).padStart(2, "0")}`;
}

/**
 * Administrator-only audio preview.
 *
 * The player streams the server-reported preferred asset. It is a private
 * editorial aid, not listener playback: it never records a play, never changes
 * preferred media and never enables a Track that the server reports as
 * unplayable. Authentication is the existing same-origin session cookie; no
 * credential or signed URL is stored in component state or local storage.
 */
export function TrackPreview({
  streamUrl,
  title,
  format,
  playable = true,
  compact = false,
}: {
  /** Server-reported relative stream path, e.g. `/api/v1/tracks/:id/stream`. */
  streamUrl: string | null | undefined;
  title: string;
  format?: string | null;
  playable?: boolean;
  compact?: boolean;
}) {
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const [playing, setPlaying] = useState(false);
  const [currentSeconds, setCurrentSeconds] = useState(0);
  const [durationSeconds, setDurationSeconds] = useState<number | null>(null);
  const [failed, setFailed] = useState(false);
  const [muted, setMuted] = useState(false);

  const usable = Boolean(streamUrl) && playable;

  const label = useMemo(() => {
    if (!usable) {
      return playable ? "No streamable asset" : "Preferred asset is not playable";
    }
    return playing ? `Pause preview of ${title}` : `Preview ${title}`;
  }, [playing, playable, title, usable]);

  useEffect(() => {
    if (audioRef.current) audioRef.current.muted = muted;
  }, [muted]);

  const toggle = async () => {
    const audio = audioRef.current;
    if (!audio || !usable) return;
    if (playing) {
      audio.pause();
      setPlaying(false);
      return;
    }
    try {
      setFailed(false);
      await audio.play();
      setPlaying(true);
    } catch {
      setPlaying(false);
      setFailed(true);
    }
  };

  const seek = (value: number) => {
    const audio = audioRef.current;
    if (!audio || durationSeconds === null) return;
    const bounded = Math.max(0, Math.min(durationSeconds, value));
    audio.currentTime = bounded;
    setCurrentSeconds(bounded);
  };

  return (
    <div
      className={`preview-player${compact ? " compact" : ""}${usable ? "" : " disabled"}`}
      role="group"
      aria-label={`Audio preview for ${title}`}
    >
      <button
        type="button"
        className="preview-toggle"
        onClick={() => void toggle()}
        disabled={!usable}
        aria-label={label}
        title={label}
      >
        {playing ? (
          <IconPlayerPause size={16} aria-hidden="true" />
        ) : (
          <IconPlayerPlay size={16} aria-hidden="true" />
        )}
      </button>

      {compact ? null : (
        <>
          <span className="preview-time num" aria-hidden="true">
            {formatSeconds(currentSeconds)} / {formatSeconds(durationSeconds)}
          </span>
          <input
            className="preview-seek"
            type="range"
            min={0}
            max={durationSeconds ?? 0}
            step={1}
            value={Math.min(currentSeconds, durationSeconds ?? 0)}
            onChange={(event) => seek(Number(event.currentTarget.value))}
            aria-label={`Seek within ${title}`}
            disabled={!usable || durationSeconds === null}
          />
        </>
      )}

      {compact ? null : (
        <button
          type="button"
          className="preview-mute"
          onClick={() => setMuted((value) => !value)}
          aria-label={muted ? "Unmute preview" : "Mute preview"}
          title={muted ? "Unmute preview" : "Mute preview"}
          disabled={!usable}
        >
          {muted ? (
            <IconVolumeOff size={16} aria-hidden="true" />
          ) : (
            <IconVolume size={16} aria-hidden="true" />
          )}
        </button>
      )}

      {format ? (
        <span className="preview-format chip">{humanizeToken(format)}</span>
      ) : null}

      {/* The browser's native controls are intentionally hidden; this component
          provides accessible equivalent controls. */}
      <audio
        ref={audioRef}
        src={streamUrl ?? undefined}
        preload="none"
        onLoadStart={() => {
          setPlaying(false);
          setCurrentSeconds(0);
          setDurationSeconds(null);
          setFailed(false);
        }}
        onPlay={() => setPlaying(true)}
        onPause={() => setPlaying(false)}
        onEnded={() => {
          setPlaying(false);
          setCurrentSeconds(0);
        }}
        onLoadedMetadata={(event) =>
          setDurationSeconds(
            Number.isFinite(event.currentTarget.duration)
              ? event.currentTarget.duration
              : null,
          )
        }
        onTimeUpdate={(event) => setCurrentSeconds(event.currentTarget.currentTime)}
        onError={() => {
          setPlaying(false);
          setFailed(true);
        }}
      />

      {failed ? (
        <span className="preview-error" role="status">
          Preview unavailable
        </span>
      ) : null}
    </div>
  );
}
