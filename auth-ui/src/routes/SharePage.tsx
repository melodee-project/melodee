import { useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import {
  Alert,
  Anchor,
  Button,
  Container,
  Group,
  Paper,
  Stack,
  Text,
  Title,
} from "@mantine/core";
import { useParams } from "react-router";
import { ApiError } from "../api/client";
import { getSharedView } from "../api/shares";
import type { ShareRecipientItem, ShareRecipientView } from "../api/schemas";
import { LoadingState } from "../components/feedback";

type LoadState = "loading" | "ready" | "unavailable" | "rate_limited" | "error";

const KIND_LABEL: Record<ShareRecipientView["kind"], string> = {
  playlist: "Shared playlist",
  release: "Shared release",
  track: "Shared track",
};

function formatDuration(durationMillis: number | null | undefined): string | null {
  if (!durationMillis || durationMillis <= 0) return null;
  const totalSeconds = Math.round(durationMillis / 1000);
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${minutes}:${String(seconds).padStart(2, "0")}`;
}

function formatExpiry(expiresAtMillis: number): string {
  const date = new Date(expiresAtMillis);
  return Number.isNaN(date.getTime()) ? "an unknown time" : date.toLocaleString();
}

function shareExpired(view: ShareRecipientView): boolean {
  return Date.now() >= view.expiresAtMillis;
}

function failureState(error: unknown): LoadState {
  if (error instanceof ApiError) {
    if (error.kind === "network") return "error";
    if (error.status === 429) return "rate_limited";
    // The API deliberately answers one bounded 404 for unknown, expired and
    // revoked links so a recipient cannot probe token state.
    if (error.status === 404 || error.status === 403) return "unavailable";
    return "error";
  }
  return "error";
}

/** Minimal branded shell for the anonymous recipient route. */
function ShareShell({ children }: { children: ReactNode }) {
  return (
    <div className="auth-shell">
      <Container size="md" py={{ base: "lg", sm: 48 }} w="100%">
        <Stack gap="lg">
          <Group justify="center" align="center" gap="sm" component="header">
            <img
              className="auth-badge"
              src={`${import.meta.env.BASE_URL}assets/brand/melodee-circular-badge.webp`}
              alt=""
              width={44}
              height={44}
            />
            <div>
              <Title order={1} size="h2" className="auth-wordmark">
                Melodee
              </Title>
              <Text size="sm" c="dimmed">
                Shared with you
              </Text>
            </div>
          </Group>
          <Paper
            withBorder
            p={{ base: "md", sm: "lg" }}
            radius="lg"
            component="main"
            className="auth-card"
          >
            {children}
          </Paper>
          <Text size="xs" c="dimmed" ta="center" component="footer">
            This is a private share. Do not forward the link unless the owner intends
            it.
          </Text>
        </Stack>
      </Container>
    </div>
  );
}

/**
 * Anonymous recipient page for a public share. It consumes only the narrow
 * public share API, never stores the token in browser storage, and never renders
 * an administration or account surface. Expiry and revocation are enforced by
 * the API; this page mirrors the resulting states.
 */
export function SharePage() {
  const { token = "" } = useParams<{ token: string }>();
  const [state, setState] = useState<LoadState>("loading");
  const [view, setView] = useState<ShareRecipientView | null>(null);
  const [items, setItems] = useState<ShareRecipientItem[]>([]);
  const [nextCursor, setNextCursor] = useState<string | null>(null);
  const [loadingMore, setLoadingMore] = useState(false);
  const [pageError, setPageError] = useState<string | null>(null);
  const [playing, setPlaying] = useState<ShareRecipientItem | null>(null);
  const [playbackError, setPlaybackError] = useState<string | null>(null);
  const [reloadKey, setReloadKey] = useState(0);
  const requestRef = useRef(0);
  const [previousLoadKey, setPreviousLoadKey] = useState<string | null>(null);
  const loadKey = `${token}|${reloadKey}`;

  if (previousLoadKey !== loadKey) {
    setPreviousLoadKey(loadKey);
    setState(token ? "loading" : "unavailable");
    setView(null);
    setItems([]);
    setNextCursor(null);
    setPageError(null);
    setPlaying(null);
    setPlaybackError(null);
  }

  useEffect(() => {
    document.title = "Shared with you · Melodee";
  }, []);

  useEffect(() => {
    if (!token) return;
    const controller = new AbortController();
    const request = requestRef.current + 1;
    requestRef.current = request;
    void getSharedView(token, null, controller.signal)
      .then((result) => {
        if (controller.signal.aborted || requestRef.current !== request) return;
        setView(result);
        setItems(result.items);
        setNextCursor(result.nextCursor ?? null);
        setState("ready");
      })
      .catch((error: unknown) => {
        if (controller.signal.aborted || requestRef.current !== request) return;
        setState(failureState(error));
      });
    return () => controller.abort();
  }, [token, reloadKey]);

  const loadMore = async () => {
    if (!nextCursor || loadingMore) return;
    setLoadingMore(true);
    setPageError(null);
    try {
      const result = await getSharedView(token, nextCursor);
      setItems((current) => [...current, ...result.items]);
      setNextCursor(result.nextCursor ?? null);
    } catch (error) {
      setPageError(
        error instanceof ApiError && error.status === 404
          ? "This share is no longer available."
          : "More Tracks could not be loaded. Check your connection and try again.",
      );
    } finally {
      setLoadingMore(false);
    }
  };

  const play = (item: ShareRecipientItem) => {
    if (view && shareExpired(view)) {
      setState("unavailable");
      return;
    }
    if (!item.playable || !item.streamPath) return;
    setPlaybackError(null);
    setPlaying(item);
  };

  if (state === "loading") {
    return (
      <ShareShell>
        <LoadingState label="Opening shared music…" />
      </ShareShell>
    );
  }

  if (state !== "ready" || !view) {
    return (
      <ShareShell>
        <Stack gap="md">
          <Title order={2}>
            {state === "unavailable"
              ? "This share is no longer available"
              : "Shared music"}
          </Title>
          {state === "unavailable" ? (
            <Alert color="yellow" role="alert">
              <Text size="sm">
                The link may have expired, been revoked by its owner, or be incorrect.
                Ask the person who shared it for a new link.
              </Text>
            </Alert>
          ) : state === "rate_limited" ? (
            <Alert color="yellow" role="alert">
              <Text size="sm">
                Too many requests reached this share. Wait a little while, then try
                again.
              </Text>
            </Alert>
          ) : (
            <Alert color="red" role="alert">
              <Text size="sm">
                The shared music could not be loaded. Check your connection and try
                again.
              </Text>
            </Alert>
          )}
          <Group>
            <Button variant="light" onClick={() => setReloadKey((value) => value + 1)}>
              Try again
            </Button>
            <Anchor href="/auth/login">Go to Melodee</Anchor>
          </Group>
        </Stack>
      </ShareShell>
    );
  }

  return (
    <ShareShell>
      <Stack gap="lg">
        <div>
          <Text size="sm" c="dimmed">
            {KIND_LABEL[view.kind]}
          </Text>
          <Title order={2}>{view.title ?? "Shared music"}</Title>
          <Text size="sm" c="dimmed" mt={4}>
            Only the Tracks in this share are available here. The link works until{" "}
            {formatExpiry(view.expiresAtMillis)}.
          </Text>
        </div>

        {playing ? (
          <Paper withBorder p="md" radius="md" component="section">
            <Stack gap="xs">
              <Text fw={600}>{playing.title}</Text>
              <audio
                key={playing.streamPath ?? playing.trackId}
                controls
                autoPlay
                preload="metadata"
                src={playing.streamPath ?? undefined}
                aria-label={`Now playing ${playing.title}`}
                onError={() =>
                  setPlaybackError(
                    "This Track could not be played. The link may have expired or the Track may no longer be available.",
                  )
                }
              />
              {playbackError ? (
                <Alert color="red" role="alert">
                  {playbackError}
                </Alert>
              ) : null}
            </Stack>
          </Paper>
        ) : null}

        {items.length === 0 ? (
          <Alert color="gray" role="status">
            This share contains no playable Tracks.
          </Alert>
        ) : (
          <Paper withBorder p={0} radius="md" component="section">
            <ul className="share-track-list" aria-label="Shared Tracks">
              {items.map((item, index) => {
                const duration = formatDuration(item.durationMillis);
                const meta = [
                  item.discNumber ? `Disc ${item.discNumber}` : null,
                  item.position ? `Track ${item.position}` : null,
                  item.section,
                  duration,
                ].filter((part): part is string => Boolean(part));
                return (
                  <li key={`${item.trackId}:${index}`} className="share-track">
                    <div className="share-track-text">
                      <Text fw={600}>{item.title}</Text>
                      {meta.length > 0 ? (
                        <Text size="xs" c="dimmed">
                          {meta.join(" · ")}
                        </Text>
                      ) : null}
                      {item.note ? (
                        <Text size="xs" c="dimmed">
                          {item.note}
                        </Text>
                      ) : null}
                    </div>
                    {item.playable && item.streamPath ? (
                      <Button
                        variant="light"
                        size="compact-sm"
                        onClick={() => play(item)}
                        aria-label={`Play ${item.title}`}
                      >
                        Play
                      </Button>
                    ) : (
                      <Text size="xs" c="dimmed">
                        Not playable
                      </Text>
                    )}
                  </li>
                );
              })}
            </ul>
          </Paper>
        )}

        {pageError ? (
          <Alert color="red" role="alert">
            {pageError}
          </Alert>
        ) : null}

        <Group justify="space-between">
          <Text size="xs" c="dimmed">
            Shared by a Melodee account. This page never shows the owner&apos;s library.
          </Text>
          {nextCursor ? (
            <Button
              variant="light"
              loading={loadingMore}
              onClick={() => void loadMore()}
            >
              Load more Tracks
            </Button>
          ) : null}
        </Group>
      </Stack>
    </ShareShell>
  );
}
