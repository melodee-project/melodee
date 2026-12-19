import { useEffect, useState } from "react";
import type { ReactNode } from "react";
import { useParams } from "react-router";
import { ApiError } from "../api/client";
import { getPublicProfile } from "../api/publicProfile";
import type { PublicProfile } from "../api/publicProfile";
import styles from "./PublicProfilePage.module.css";

const BRAND_BADGE = `${import.meta.env.BASE_URL}assets/brand/melodee-circular-badge.webp`;

type LoadState = "loading" | "ready" | "unavailable" | "rate_limited" | "error";
type ShareState = "idle" | "copied" | "failed";

interface DailyPoint {
  date: string;
  plays: number;
}

function browserTimezone(): string {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
  } catch {
    return "UTC";
  }
}

function formatNumber(value: number): string {
  return new Intl.NumberFormat().format(value);
}

function formatListeningTime(millis: number): string {
  if (millis <= 0) return "0 h";
  const hours = millis / 3_600_000;
  if (hours >= 100) return `${formatNumber(Math.round(hours))} h`;
  if (hours >= 1) {
    const formatted = new Intl.NumberFormat(undefined, {
      maximumFractionDigits: 1,
    }).format(hours);
    return `${formatted} h`;
  }
  return `${formatNumber(Math.max(1, Math.round(millis / 60_000)))} min`;
}

function formatDuration(millis: number | null): string {
  if (millis === null || millis <= 0) return "—";
  const totalSeconds = Math.round(millis / 1000);
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = totalSeconds % 60;
  const paddedSeconds = String(seconds).padStart(2, "0");
  if (hours > 0) {
    return `${hours}:${String(minutes).padStart(2, "0")}:${paddedSeconds}`;
  }
  return `${minutes}:${paddedSeconds}`;
}

function formatMonthYear(millis: number): string {
  return new Intl.DateTimeFormat(undefined, {
    month: "long",
    year: "numeric",
  }).format(new Date(millis));
}

function formatRelativeTime(millis: number): string {
  const elapsed = Math.max(0, Date.now() - millis);
  const minutes = Math.floor(elapsed / 60_000);
  if (minutes < 1) return "Just now";
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours} h ago`;
  const days = Math.floor(hours / 24);
  if (days === 1) return "Yesterday";
  if (days < 7) return `${days} d ago`;
  return new Intl.DateTimeFormat(undefined, {
    month: "short",
    day: "numeric",
  }).format(new Date(millis));
}

function initials(value: string): string {
  const words = value.trim().split(/\s+/).filter(Boolean);
  const first = words[0];
  if (!first) return "?";
  if (words.length === 1) return first.slice(0, 2).toUpperCase();
  const last = words[words.length - 1] ?? first;
  return `${first.charAt(0)}${last.charAt(0)}`.toUpperCase();
}

function displayWebsite(url: string): string {
  return url.replace(/^https?:\/\//i, "").replace(/\/$/, "");
}

function buildDailySeries(profile: PublicProfile): DailyPoint[] {
  const byDate = new Map(profile.stats.days.map((day) => [day.date, day.plays]));
  const formatter = new Intl.DateTimeFormat("en-CA", {
    timeZone: profile.stats.timezone,
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
  });
  const dateKey = (millis: number): string => {
    const parts = formatter.formatToParts(new Date(millis));
    const part = (type: Intl.DateTimeFormatPartTypes): string =>
      parts.find((entry) => entry.type === type)?.value ?? "";
    return `${part("year")}-${part("month")}-${part("day")}`;
  };
  const dates = new Set<string>();
  for (
    let time = profile.stats.fromMillis;
    time < profile.stats.toMillis;
    time += 12 * 60 * 60 * 1000
  ) {
    dates.add(dateKey(time));
  }
  if (profile.stats.toMillis > profile.stats.fromMillis) {
    dates.add(dateKey(profile.stats.toMillis - 1));
  }
  return [...dates].sort().map((date) => ({ date, plays: byDate.get(date) ?? 0 }));
}

function CalendarIcon() {
  return (
    <svg
      width="13"
      height="13"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <rect x="3" y="4" width="18" height="18" rx="3" />
      <path d="M16 2v4M8 2v4M3 10h18" />
    </svg>
  );
}

function GlobeIcon() {
  return (
    <svg
      width="13"
      height="13"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <circle cx="12" cy="12" r="9" />
      <path d="M3 12h18M12 3a15 15 0 0 1 0 18M12 3a15 15 0 0 0 0 18" />
    </svg>
  );
}

function LinkIcon() {
  return (
    <svg
      width="15"
      height="15"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" />
      <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" />
    </svg>
  );
}

function MailIcon() {
  return (
    <svg
      width="13"
      height="13"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <rect x="3" y="5" width="18" height="14" rx="3" />
      <path d="m3 7 9 6 9-6" />
    </svg>
  );
}

function ShieldIcon() {
  return (
    <svg
      width="17"
      height="17"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z" />
      <path d="m9 12 2 2 4-4" />
    </svg>
  );
}

function PublicHeader() {
  return (
    <header className={styles.siteHeader}>
      <div className={styles.siteHeaderInner}>
        <a className={styles.brand} href="/" aria-label="Melodee home">
          <img src={BRAND_BADGE} alt="" />
          <span className={styles.brandName}>Melodee</span>
        </a>
        <span className={styles.headerDivider} aria-hidden="true" />
        <span className={styles.headerContext}>Listener profile</span>
        <div className={styles.headerActions}>
          <a className={styles.headerLink} href="/auth/login">
            Sign in
          </a>
          <a
            className={`${styles.btn} ${styles.btnPrimary} ${styles.btnSm}`}
            href="/auth/login"
          >
            Open Melodee
          </a>
        </div>
      </div>
    </header>
  );
}

function PublicFooter() {
  return (
    <footer className={styles.siteFooter}>
      <div className={styles.footerBrand}>
        <img src={BRAND_BADGE} alt="" />
        <span>Melodee · Music, kept close.</span>
      </div>
      <div className={styles.footerLinks}>
        <a href="/auth/login">Sign in</a>
      </div>
    </footer>
  );
}

function ProfileShell({ children }: { children: ReactNode }) {
  return (
    <div className={styles.page}>
      <PublicHeader />
      <main className={styles.pageShell}>{children}</main>
      <PublicFooter />
    </div>
  );
}

function EmptyPlaylists() {
  return <p className={styles.emptyCopy}>No public playlists yet.</p>;
}

function StateCard({
  title,
  children,
  actions,
}: {
  title: string;
  children: ReactNode;
  actions?: ReactNode;
}) {
  return (
    <section className={`${styles.card} ${styles.publicProfileState}`} role="alert">
      <h1>{title}</h1>
      {children}
      {actions ? <div className={styles.stateActions}>{actions}</div> : null}
    </section>
  );
}

export function PublicProfilePage() {
  const params = useParams<{ identifier: string }>();
  const identifier = params.identifier ?? "";
  const [state, setState] = useState<LoadState>("loading");
  const [profile, setProfile] = useState<PublicProfile | null>(null);
  const [avatarFailed, setAvatarFailed] = useState(false);
  const [shareState, setShareState] = useState<ShareState>("idle");
  const [reloadKey, setReloadKey] = useState(0);
  const [previousLoadKey, setPreviousLoadKey] = useState<string | null>(null);
  const loadKey = `${identifier}|${reloadKey}`;

  // Reset the visible state before a new fetch starts. Updating during render
  // from a changed key is the same deliberate pattern used by the share page
  // and avoids a synchronous setState cascade inside the effect.
  if (previousLoadKey !== loadKey) {
    setPreviousLoadKey(loadKey);
    setProfile(null);
    setAvatarFailed(false);
    setShareState("idle");
    setState(identifier ? "loading" : "unavailable");
  }

  useEffect(() => {
    if (!identifier) return;
    const controller = new AbortController();
    void getPublicProfile(identifier, browserTimezone(), controller.signal)
      .then((data) => {
        if (controller.signal.aborted) return;
        setProfile(data);
        setState("ready");
      })
      .catch((error: unknown) => {
        if (controller.signal.aborted) return;
        if (error instanceof ApiError) {
          if (error.status === 429) {
            setState("rate_limited");
            return;
          }
          if (error.status === 404 || error.status === 403) {
            setState("unavailable");
            return;
          }
        }
        setState("error");
      });
    return () => controller.abort();
  }, [identifier, reloadKey]);

  useEffect(() => {
    if (profile) {
      document.title = `${profile.displayName} · Melodee`;
    } else if (state === "unavailable") {
      document.title = "Profile not available · Melodee";
    } else {
      document.title = "Listener profile · Melodee";
    }
  }, [profile, state]);

  const shareProfile = () => {
    if (!profile) return;
    const url = `${window.location.origin}${profile.profilePath}`;
    if (!navigator.clipboard) {
      setShareState("failed");
      return;
    }
    void navigator.clipboard
      .writeText(url)
      .then(() => setShareState("copied"))
      .catch(() => setShareState("failed"));
  };

  if (state === "loading") {
    return (
      <ProfileShell>
        <section
          className={`${styles.card} ${styles.publicProfileState}`}
          role="status"
        >
          <div className={styles.stateSpinner} aria-hidden="true" />
          <h1>Loading profile…</h1>
          <p>Opening this public listening profile.</p>
        </section>
      </ProfileShell>
    );
  }

  if (state === "unavailable") {
    return (
      <ProfileShell>
        <StateCard
          title="This profile is not available"
          actions={
            <a className={`${styles.btn} ${styles.btnPrimary}`} href="/auth/login">
              Open Melodee
            </a>
          }
        >
          <p>It may be private, turned off, or the address may be incorrect.</p>
          <p>Melodee profiles are opted in by their owners.</p>
        </StateCard>
      </ProfileShell>
    );
  }

  if (state === "rate_limited") {
    return (
      <ProfileShell>
        <StateCard title="Too many requests">
          <p>
            Melodee could not load this profile because this connection has made too
            many requests.
          </p>
          <p>Wait a moment, then try again.</p>
        </StateCard>
      </ProfileShell>
    );
  }

  if (state === "error" || !profile) {
    return (
      <ProfileShell>
        <StateCard
          title="This profile could not be loaded"
          actions={
            <button
              className={`${styles.btn} ${styles.btnPrimary}`}
              type="button"
              onClick={() => setReloadKey((key) => key + 1)}
            >
              Try again
            </button>
          }
        >
          <p>Check your connection and try again.</p>
        </StateCard>
      </ProfileShell>
    );
  }

  const series = buildDailySeries(profile);
  const maxPlays = Math.max(1, ...series.map((point) => point.plays));
  const labelIndexes =
    series.length === 0
      ? []
      : [
          0,
          Math.floor((series.length - 1) / 4),
          Math.floor((series.length - 1) / 2),
          Math.floor(((series.length - 1) * 3) / 4),
          series.length - 1,
        ];
  const uniqueLabelIndexes = [...new Set(labelIndexes)];
  const chartLabels = uniqueLabelIndexes.map((index) => {
    const date = series[index]?.date;
    if (!date) return "";
    return date
      .slice(5)
      .split("-")
      .map((part) => String(Number(part)))
      .join("/");
  });
  const shareLabel =
    shareState === "copied"
      ? "Link copied"
      : shareState === "failed"
        ? "Copy failed"
        : "Share profile";

  return (
    <ProfileShell>
      <section className={styles.hero} aria-labelledby="profile-name">
        <div className={styles.heroBanner} aria-hidden="true">
          <img className={styles.heroWatermark} src={BRAND_BADGE} alt="" />
          <span className={styles.heroBannerCopy}>Public profile</span>
        </div>
        <div className={styles.heroBody}>
          <div className={styles.heroIdentity}>
            <div className={styles.avatarWrap} aria-hidden="true">
              {profile.avatarUrl && !avatarFailed ? (
                <img
                  className={styles.avatar}
                  src={profile.avatarUrl}
                  alt=""
                  onError={() => setAvatarFailed(true)}
                />
              ) : (
                <div className={styles.avatar}>{initials(profile.displayName)}</div>
              )}
            </div>
            <div className={styles.heroCopy}>
              <div className={styles.eyebrow}>Listener</div>
              <div className={styles.heroTitleRow}>
                <h1 id="profile-name">{profile.displayName}</h1>
              </div>
              {profile.tagline ? <p className={styles.bio}>{profile.tagline}</p> : null}
              {profile.websiteUrl || profile.email ? (
                <div className={styles.chipRow}>
                  {profile.websiteUrl ? (
                    <a
                      className={`${styles.chip} ${styles.chipLink}`}
                      href={profile.websiteUrl}
                      target="_blank"
                      rel="nofollow ugc noopener noreferrer"
                      title={profile.websiteUrl}
                    >
                      <GlobeIcon />
                      <span className={styles.chipText}>
                        {displayWebsite(profile.websiteUrl)}
                      </span>
                    </a>
                  ) : null}
                  {profile.email ? (
                    <a
                      className={`${styles.chip} ${styles.chipLink}`}
                      href={`mailto:${profile.email}`}
                    >
                      <MailIcon />
                      <span className={styles.chipText}>{profile.email}</span>
                    </a>
                  ) : null}
                </div>
              ) : null}
              <div className={styles.heroMeta}>
                <span>
                  <CalendarIcon />
                  Listening since {formatMonthYear(profile.createdAtMillis)}
                </span>
                <span>
                  <GlobeIcon />
                  Visible to anyone with the link
                </span>
              </div>
            </div>
            <div className={styles.heroActions}>
              <button
                className={`${styles.btn} ${styles.btnPrimary}`}
                type="button"
                onClick={shareProfile}
              >
                <LinkIcon />
                <span aria-live="polite">{shareLabel}</span>
              </button>
            </div>
          </div>
        </div>
      </section>

      <section className={styles.statsCard} aria-labelledby="stats-title">
        <div className={styles.statsHead}>
          <h2 id="stats-title">Listening at a glance</h2>
          <span className={styles.pill}>All-time</span>
        </div>
        <div className={styles.statGrid}>
          <div className={styles.stat}>
            <div className={styles.statLabel}>Plays</div>
            <div className={styles.statValue}>
              {formatNumber(profile.counts.qualifiedPlays)}
            </div>
          </div>
          <div className={styles.stat}>
            <div className={styles.statLabel}>Listened</div>
            <div className={styles.statValue}>
              {formatListeningTime(profile.counts.playedMillis)}
            </div>
          </div>
          <div className={styles.stat}>
            <div className={styles.statLabel}>Artists</div>
            <div className={styles.statValue}>
              {formatNumber(profile.counts.distinctArtists)}
            </div>
          </div>
          <div className={styles.stat}>
            <div className={styles.statLabel}>Releases</div>
            <div className={styles.statValue}>
              {formatNumber(profile.counts.distinctReleases)}
            </div>
          </div>
        </div>
      </section>

      <div className={styles.contentGrid}>
        <div className={styles.colMain}>
          <section
            className={`${styles.card} ${styles.cardPad}`}
            aria-labelledby="artists-title"
          >
            <div className={styles.sectionHead}>
              <h2 id="artists-title">Top artists</h2>
              <span className={styles.pill}>Last 30 days</span>
            </div>
            {profile.stats.topArtists.length > 0 ? (
              <div className={styles.artistGrid}>
                {profile.stats.topArtists.map((artist) => (
                  <article className={styles.artistCard} key={artist.artistId}>
                    <img
                      className={styles.artistCover}
                      src={artist.artworkUrl}
                      alt=""
                      loading="lazy"
                    />
                    <div className={styles.artistName}>{artist.name}</div>
                    <div className={styles.artistPlays}>
                      {formatNumber(artist.plays)} plays
                    </div>
                  </article>
                ))}
              </div>
            ) : (
              <p className={styles.emptyCopy}>No listening activity in this window.</p>
            )}
          </section>

          <section
            className={`${styles.card} ${styles.cardPad}`}
            aria-labelledby="tracks-title"
          >
            <div className={styles.sectionHead}>
              <h2 id="tracks-title">Most played Tracks</h2>
              <span className={styles.pill}>Last 30 days</span>
            </div>
            {profile.stats.topTracks.length > 0 ? (
              <table className={styles.trackTable}>
                <thead>
                  <tr>
                    <th scope="col">#</th>
                    <th scope="col">Track</th>
                    <th scope="col" className={styles.plays}>
                      Plays
                    </th>
                    <th scope="col" className={styles.duration}>
                      Length
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {profile.stats.topTracks.map((track, index) => (
                    <tr key={track.trackId}>
                      <td className={styles.rank}>
                        {String(index + 1).padStart(2, "0")}
                      </td>
                      <td>
                        <div className={styles.trackCell}>
                          <img
                            className={styles.trackCover}
                            src={track.artworkUrl}
                            alt=""
                            loading="lazy"
                          />
                          <div>
                            <div className={styles.trackTitle}>{track.title}</div>
                            <div className={styles.trackArtist}>
                              {track.artistName ?? "Unknown Artist"}
                            </div>
                          </div>
                        </div>
                      </td>
                      <td className={`${styles.plays} ${styles.trackPlays}`}>
                        {formatNumber(track.plays)}
                      </td>
                      <td className={`${styles.duration} ${styles.trackDuration}`}>
                        {formatDuration(track.durationMillis)}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            ) : (
              <p className={styles.emptyCopy}>No Track plays in this window.</p>
            )}
          </section>

          <section
            className={`${styles.card} ${styles.cardPad}`}
            aria-labelledby="rhythm-title"
          >
            <div className={styles.sectionHead}>
              <h2 id="rhythm-title">Listening rhythm</h2>
              <span className={styles.pill}>Last 30 days</span>
            </div>
            <div className={styles.chartFacts}>
              <span>
                <strong>
                  {formatListeningTime(profile.stats.totals.playedMillis)}
                </strong>{" "}
                listened
              </span>
              <span>
                <strong>{formatNumber(profile.stats.totals.plays)}</strong> plays
              </span>
            </div>
            {series.length > 0 ? (
              <>
                <div
                  className={styles.chartBars}
                  role="img"
                  aria-label="Daily qualified plays in the current profile statistics window"
                  style={{
                    gridTemplateColumns: `repeat(${series.length}, minmax(0, 1fr))`,
                  }}
                >
                  {series.map((point) => (
                    <span
                      key={point.date}
                      className={`${styles.chartBar}${
                        point.plays === maxPlays && maxPlays > 0
                          ? ` ${styles.peak}`
                          : ""
                      }`}
                      style={{
                        height: `${Math.max(4, Math.round((point.plays / maxPlays) * 100))}%`,
                      }}
                    />
                  ))}
                </div>
                <div className={styles.chartLabels} aria-hidden="true">
                  {chartLabels.map((label, index) => (
                    <span key={`${label}-${index}`}>{label}</span>
                  ))}
                </div>
              </>
            ) : (
              <p className={styles.emptyCopy}>No listening activity in this window.</p>
            )}
          </section>
        </div>

        <aside className={styles.colSide} aria-label="Profile highlights">
          <section
            className={`${styles.card} ${styles.sideCard}`}
            aria-labelledby="playlists-title"
          >
            <div className={styles.sideHead}>
              <h2 id="playlists-title">Public playlists</h2>
              <span className={styles.pill}>{profile.playlists.length}</span>
            </div>
            {profile.playlists.length > 0 ? (
              <div className={styles.playlistList}>
                {profile.playlists.map((playlist) => (
                  <div className={styles.playlistRow} key={playlist.id}>
                    {playlist.artworkUrl ? (
                      <img
                        className={styles.playlistCover}
                        src={playlist.artworkUrl}
                        alt=""
                        loading="lazy"
                      />
                    ) : (
                      <div className={styles.playlistFallback} aria-hidden="true">
                        {initials(playlist.title)}
                      </div>
                    )}
                    <div className={styles.rowInfo}>
                      <div className={styles.rowTitle}>{playlist.title}</div>
                      <div className={styles.rowMeta}>
                        {playlist.kind === "dynamic"
                          ? "Dynamic playlist"
                          : `${formatNumber(playlist.entryCount)} Tracks`}
                      </div>
                    </div>
                  </div>
                ))}
              </div>
            ) : (
              <EmptyPlaylists />
            )}
          </section>

          <section
            className={`${styles.card} ${styles.sideCard}`}
            aria-labelledby="releases-title"
          >
            <div className={styles.sideHead}>
              <h2 id="releases-title">Top releases</h2>
              <span className={styles.pill}>Last 30 days</span>
            </div>
            {profile.stats.topReleases.length > 0 ? (
              <div className={styles.releaseList}>
                {profile.stats.topReleases.map((release) => (
                  <div className={styles.releaseRow} key={release.releaseId}>
                    <img
                      className={styles.releaseCover}
                      src={release.artworkUrl}
                      alt=""
                      loading="lazy"
                    />
                    <div className={styles.rowInfo}>
                      <div className={styles.rowTitle}>{release.title}</div>
                      <div className={styles.rowMeta}>
                        {release.artistName ?? "Unknown Artist"}
                      </div>
                    </div>
                    <div className={styles.rowEnd}>
                      {formatNumber(release.plays)} plays
                    </div>
                  </div>
                ))}
              </div>
            ) : (
              <p className={styles.emptyCopy}>No Release plays in this window.</p>
            )}
          </section>

          <section
            className={`${styles.card} ${styles.sideCard}`}
            aria-labelledby="recent-title"
          >
            <div className={styles.sideHead}>
              <h2 id="recent-title">Recently played</h2>
              <span className={styles.pill}>Public</span>
            </div>
            {profile.recentActivity.length > 0 ? (
              <div className={styles.recentList}>
                {profile.recentActivity.map((event) => (
                  <div className={styles.recentRow} key={event.id}>
                    <img
                      className={styles.recentCover}
                      src={event.artworkUrl}
                      alt=""
                      loading="lazy"
                    />
                    <div className={styles.rowInfo}>
                      <div className={styles.rowTitle}>{event.title}</div>
                      <div className={styles.rowMeta}>
                        {event.artistName ?? "Unknown Artist"}
                      </div>
                    </div>
                    <div className={styles.rowEnd}>
                      {formatRelativeTime(event.occurredAtMillis)}
                    </div>
                  </div>
                ))}
              </div>
            ) : (
              <p className={styles.emptyCopy}>No recent plays to show.</p>
            )}
          </section>
        </aside>
      </div>

      <div className={styles.privacyNote} role="note">
        <ShieldIcon />
        <div>
          <strong>Shared by {profile.displayName}.</strong> This public profile shows
          listening highlights and only the personal details {profile.displayName} chose
          to display. Devices, sessions, credentials and account settings are never
          included. {profile.displayName} can change or unshare this profile at any
          time.
        </div>
      </div>
    </ProfileShell>
  );
}
