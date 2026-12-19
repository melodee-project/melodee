import { z } from "zod";
import { getAnonymousJson } from "./client";
import { millis, uuid } from "./schemas";

const nullableMillis = millis.nullable();
const nullableUuid = uuid.nullable();
const nullableText = (max: number) => z.string().max(max).nullable();

const publicProfileCountsSchema = z.object({
  qualifiedPlays: z.number().int().nonnegative(),
  playedMillis: millis,
  distinctTracks: z.number().int().nonnegative(),
  distinctArtists: z.number().int().nonnegative(),
  distinctReleases: z.number().int().nonnegative(),
});

const publicProfileTrackSchema = z.object({
  trackId: uuid,
  title: z.string().min(1).max(1000),
  artistId: nullableUuid,
  artistName: nullableText(1000),
  releaseId: nullableUuid,
  releaseTitle: nullableText(1000),
  durationMillis: nullableMillis,
  plays: z.number().int().nonnegative(),
  playedMillis: millis,
  artworkUrl: z.string().min(1).max(2048),
});

const publicProfileArtistSchema = z.object({
  artistId: uuid,
  name: z.string().min(1).max(1000),
  plays: z.number().int().nonnegative(),
  playedMillis: millis,
  artworkUrl: z.string().min(1).max(2048),
});

const publicProfileReleaseSchema = z.object({
  releaseId: uuid,
  title: z.string().min(1).max(1000),
  artistId: nullableUuid,
  artistName: nullableText(1000),
  plays: z.number().int().nonnegative(),
  playedMillis: millis,
  artworkUrl: z.string().min(1).max(2048),
});

const publicProfileActivitySchema = z.object({
  id: uuid,
  trackId: uuid,
  title: z.string().min(1).max(1000),
  artistId: nullableUuid,
  artistName: nullableText(1000),
  releaseId: nullableUuid,
  releaseTitle: nullableText(1000),
  occurredAtMillis: millis,
  playedMillis: millis,
  durationMillis: nullableMillis,
  artworkUrl: z.string().min(1).max(2048),
});

const publicProfilePlaylistSchema = z.object({
  id: uuid,
  title: z.string().min(1).max(200),
  description: nullableText(2000),
  kind: z.enum(["static", "dynamic", "concert"]),
  entryCount: z.number().int().nonnegative(),
  updatedAtMillis: millis,
  artworkUrl: z.string().min(1).max(2048).nullable(),
});

const profileDaySchema = z.object({
  date: z.string().min(1).max(32),
  plays: z.number().int().nonnegative(),
  playedMillis: millis,
});

const profileTotalsSchema = z.object({
  plays: z.number().int().nonnegative(),
  playedMillis: millis,
  distinctTracks: z.number().int().nonnegative(),
  distinctArtists: z.number().int().nonnegative(),
  distinctReleases: z.number().int().nonnegative(),
});

const publicProfileStatsSchema = z.object({
  fromMillis: millis,
  toMillis: millis,
  timezone: z.string().min(1).max(64),
  totals: profileTotalsSchema,
  days: z.array(profileDaySchema),
  topTracks: z.array(publicProfileTrackSchema).max(5),
  topArtists: z.array(publicProfileArtistSchema).max(5),
  topReleases: z.array(publicProfileReleaseSchema).max(5),
});

export const publicProfileSchema = z.object({
  generatedAtMillis: millis,
  profileKey: z.string().regex(/^[0-9a-f]{32}$/),
  profilePath: z.string().min(1).max(2048),
  displayName: z.string().min(1).max(200),
  tagline: nullableText(200),
  createdAtMillis: millis,
  email: nullableText(320),
  websiteUrl: nullableText(500),
  avatarUrl: z.string().min(1).max(2048).nullable(),
  counts: publicProfileCountsSchema,
  stats: publicProfileStatsSchema,
  recentActivity: z.array(publicProfileActivitySchema).max(20),
  playlists: z.array(publicProfilePlaylistSchema).max(20),
});
export type PublicProfile = z.infer<typeof publicProfileSchema>;

export function getPublicProfile(
  identifier: string,
  timezone: string,
  signal?: AbortSignal,
): Promise<PublicProfile> {
  const query = timezone ? `?timezone=${encodeURIComponent(timezone)}` : "";
  return getAnonymousJson(
    `/api/v1/public/profiles/${encodeURIComponent(identifier)}${query}`,
    publicProfileSchema,
    signal,
  );
}
