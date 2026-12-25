// Deterministic synthetic fixture data for the test-only mock API and browser
// acceptance runs. No real collection metadata, accounts, credentials, media,
// private paths or production values appear here. IDs are fixed UUIDs so route
// deep links and cursor pagination are reproducible.

const uuid = (n) => {
  const head = ((n * 2654435761) >>> 0).toString(16).padStart(8, "0");
  return `${head}-0000-4000-8000-${String(n).padStart(12, "0")}`;
};

export const ids = {
  tracks: Array.from({ length: 12 }, (_, i) => uuid(100 + i)),
  artists: Array.from({ length: 6 }, (_, i) => uuid(200 + i)),
  releases: Array.from({ length: 8 }, (_, i) => uuid(300 + i)),
  volumes: [uuid(400), uuid(401)],
  assets: Array.from({ length: 9 }, (_, i) => uuid(500 + i)),
  jobs: Array.from({ length: 9 }, (_, i) => uuid(600 + i)),
  schedules: [uuid(700), uuid(701)],
  reviews: Array.from({ length: 3 }, (_, i) => uuid(800 + i)),
  accounts: [uuid(900), uuid(901), uuid(902), uuid(903)],
  sessions: [uuid(950), uuid(951), uuid(952)],
  tokens: [uuid(960), uuid(961)],
  compat: [uuid(970), uuid(971)],
  snapshots: [uuid(980), uuid(981)],
  artwork: uuid(990),
  merge: uuid(995),
  curations: [uuid(1100), uuid(1101)],
  curationReferences: [uuid(1200)],
  curationSources: [uuid(1300)],
};

const artistNames = [
  "Blue District",
  "Tidal Forms",
  "Nova Ensemble",
  "The Quiet Hours",
  "Mira Vale",
  "Harbor Choir",
];
const releaseTitles = [
  "Tidal Forms",
  "Blue District",
  "Low Light",
  "Field Notes",
  "Winter Rooms",
  "Collected Signals",
  "Live at the Harbor",
  "Night Archive",
];
const trackTitles = [
  "Tidal Forms",
  "Low Tide",
  "Blue District",
  "Harbor Lights",
  "Field Notes",
  "Quiet Hours",
  "Winter Rooms",
  "Signals",
  "Night Archive",
  "Long Way Home",
  "Glass Morning",
  "Tidal Forms (Live)",
];
const genres = [
  "Ambient",
  "Electronic",
  "Jazz",
  "Rock",
  "Classical",
  "Folk",
  "Soul",
  "Soundtrack",
];

export const artists = artistNames.map((name, i) => ({
  id: ids.artists[i],
  name,
  kind: i === 0 ? "group" : i === 2 ? "ensemble" : "person",
  createdAtMillis: 1_700_000_000_000 + i * 86_400_000,
  updatedAtMillis: 1_700_000_000_000 + i * 86_400_000 + 3_600_000,
}));

export const releases = releaseTitles.map((title, i) => ({
  id: ids.releases[i],
  title,
  kind: i === 7 ? "virtual" : "real",
  classification: i === 6 ? "live" : i === 5 ? "compilation" : "studio",
  originalYear: 1998 + i,
  revision: i + 1,
  hasPrimaryArtwork: i !== 6,
  mainArtist: artists[i % artists.length],
  createdAtMillis: 1_700_000_000_000 + i * 86_400_000,
  updatedAtMillis: 1_700_500_000_000 + i * 86_400_000,
}));

export const tracks = trackTitles.map((title, i) => ({
  id: ids.tracks[i],
  title,
  durationMs: 180_000 + i * 13_000,
  favorite: i % 3 === 0,
  genres: [genres[i % genres.length], genres[(i + 2) % genres.length]],
  membershipReleaseId: ids.releases[i % ids.releases.length],
  position: (i % 7) + 1,
  disc: 1,
}));

export const trackDetails = Object.fromEntries(
  tracks.map((track, i) => [
    track.id,
    {
      id: track.id,
      title: track.title,
      durationMs: track.durationMs,
      favorite: track.favorite,
      genres: track.genres,
      revision: 1,
      credits: [],
      memberships: [],
      membershipTotal: 0,
      membershipsTruncated: false,
      preferredAsset:
        i < 8
          ? {
              id: ids.assets[i],
              format: "flac",
              digest: `sha256:${String(i).padStart(4, "0")}${"a".repeat(60)}`,
              playable: i !== 6,
              streamUrl: `/api/v1/tracks/${track.id}/stream`,
            }
          : undefined,
    },
  ]),
);

export const releaseDetails = Object.fromEntries(
  releases.map((release, i) => [
    release.id,
    {
      ...release,
      tracks: tracks
        .filter((track) => track.membershipReleaseId === release.id)
        .map((track, position) => ({
          id: uuid(1000 + i * 10 + position),
          discNumber: 1,
          position: position + 1,
          isAddition: false,
          displayTitle: track.title,
          track: { id: track.id, title: track.title },
        })),
    },
  ]),
);

export const volumes = [
  {
    id: ids.volumes[0],
    name: "music-primary",
    kind: "local",
    mountPath: "/srv/melodee/music",
    status: "active",
    ownerEpoch: 7,
    priority: 100,
    minFreeBytes: 20_000_000_000,
  },
  {
    id: ids.volumes[1],
    name: "music-archive",
    kind: "local",
    mountPath: "/srv/melodee/archive",
    status: "locked",
    ownerEpoch: 3,
    priority: 50,
    minFreeBytes: 10_000_000_000,
  },
];

const lifecycle = [
  "available",
  "available",
  "available",
  "quarantined",
  "available",
  "staged",
  "available",
  "retired",
  "available",
];
export const assets = ids.assets.map((id, i) => ({
  id,
  trackId: ids.tracks[i % ids.tracks.length],
  mediaFormat: i % 3 === 0 ? "flac" : i % 3 === 1 ? "mp3" : "opus",
  digestAlgorithm: "sha256",
  contentDigest: `${"b".repeat(60)}${i}`,
  storageVolumeId: ids.volumes[i % 2],
  relativePath: `artist/${i}/track-${i}.${i % 3 === 0 ? "flac" : i % 3 === 1 ? "mp3" : "opus"}`,
  byteSize: 20_000_000 + i * 1_000_000,
  durationMs: 180_000 + i * 5_000,
  sampleRateHz: i % 2 === 0 ? 44100 : 48000,
  channelCount: 2,
  bitrateKbps: i % 3 === 0 ? 900 : 320,
  lifecycleState: lifecycle[i],
  locationState: i === 7 ? "retired" : "published",
  preferred: i < 8 && i % 2 === 0,
  quarantined: lifecycle[i] === "quarantined",
  locked: i === 2,
  available: lifecycle[i] === "available",
  createdAtMs: Date.UTC(2026, 9, 1 + i),
  locationCreatedAtMs: Date.UTC(2026, 9, 2 + i),
  verifiedAtMs: Date.UTC(2026, 9, 3 + i),
  quarantinedAtMs: lifecycle[i] === "quarantined" ? Date.UTC(2026, 9, 4 + i) : null,
}));

const jobStates = [
  "running",
  "running",
  "queued",
  "queued",
  "queued",
  "succeeded",
  "succeeded",
  "failed",
  "cancelled",
];
const jobKinds = [
  "ingest",
  "normalize",
  "probe",
  "publish",
  "report",
  "ingest",
  "cleanup",
  "ingest",
  "reconcile",
];
export const jobs = ids.jobs.map((id, i) => ({
  id,
  kind: jobKinds[i],
  state: jobStates[i],
  priority: i % 4,
  createdAtMs: Date.UTC(2026, 10, 30, 8, i * 5),
  runAfterMs: Date.UTC(2026, 10, 30, 8, i * 5),
  startedAtMs: ["running", "succeeded", "failed", "cancelled"].includes(jobStates[i])
    ? Date.UTC(2026, 10, 30, 8, i * 5 + 1)
    : null,
  completedAtMs: ["succeeded", "failed", "cancelled"].includes(jobStates[i])
    ? Date.UTC(2026, 10, 30, 8, i * 5 + 10)
    : null,
  updatedAtMs: Date.UTC(2026, 10, 30, 9, i),
  stage:
    jobStates[i] === "running"
      ? i === 0
        ? "discover"
        : "encode"
      : jobStates[i] === "queued"
        ? "admit"
        : "done",
  percent:
    i === 0
      ? 78
      : i === 1
        ? 46
        : ["succeeded", "failed"].includes(jobStates[i])
          ? 100
          : null,
  processedBytes: i * 1_000_000,
  processedItems: i * 3,
  totalItems: i < 2 ? 20 : null,
  attempts: i === 7 ? 3 : 1,
  maxAttempts: 5,
  retryEligible: jobStates[i] === "failed",
  cancelEligible: ["running", "queued"].includes(jobStates[i]),
  scheduleId: i === 4 ? ids.schedules[0] : null,
  storageVolumeId: i < 5 ? ids.volumes[0] : null,
  failureClass: jobStates[i] === "failed" ? "permanent" : null,
  failureSummary:
    jobStates[i] === "failed" ? "Required field missing in source metadata" : null,
  correlationId: jobStates[i] === "failed" ? `req-fixture-${i}` : null,
}));

export const jobSnapshots = Object.fromEntries(
  jobs.map((job) => [
    job.id,
    {
      id: job.id,
      kind: job.kind,
      state: job.state,
      cancelRequested: job.state === "running" && job.id === ids.jobs[1],
      stage: job.stage,
      percent: job.percent,
      bytesProcessed: job.processedBytes,
    },
  ]),
);

export const controls = ["ingest", "normalize", "report"].map((kind, i) => ({
  kind,
  enabled: true,
  paused: i === 2,
  maxRunning: 2 + i,
  priorityDelta: i - 1,
  timeoutMs: 900_000,
  maxAttempts: 5,
  retryDelayMs: 30_000,
  batchSize: 25,
  revision: 4 + i,
}));

export const schedules = ids.schedules.map((id, i) => ({
  id,
  kind: i === 0 ? "report" : "cleanup",
  intervalMs: i === 0 ? 86_400_000 : 3_600_000,
  nextRunAtMs: Date.UTC(2026, 11, 1, 3, 0),
  enabled: i === 0,
  overlapPolicy: i === 0 ? "coalesce" : "skip",
  revision: 2 + i,
  hasPayload: false,
}));

export const reviews = ids.reviews.map((id, i) => ({
  id,
  operationId: uuid(1100 + i),
  generation: i + 1,
  subject: ["Tidal Forms / 01.flac", "Blue District / 04.flac", "Live at the Harbor"][
    i
  ],
  reasonCode: ["required_field_missing", "ambiguous_match", "release_classification"][
    i
  ],
  missingFields: i === 0 ? ["originalYear", "mainArtist"] : [],
  state: i === 2 ? "resolved" : "open",
}));

export const reviewDetails = Object.fromEntries(
  reviews.map((review, i) => [
    review.id,
    {
      ...review,
      operationKind: i === 1 ? "ingest" : "reconcile",
      namespace: i === 1 ? "artist.match" : "release.lookup",
      discoveredAtMs: Date.UTC(2026, 10, 29, 10 + i),
      sourcePath: `incoming/${i}/release`,
      createdAtMs: Date.UTC(2026, 10, 29, 10 + i),
      resolvedAtMs: review.state === "resolved" ? Date.UTC(2026, 10, 30, 9) : null,
      resolutionNote: review.state === "resolved" ? "Evidence reviewed" : null,
      evidence: [
        { kind: "source_path", summary: `incoming/${i}/release` },
        { kind: "missing_field", summary: review.missingFields.join(", ") || "none" },
        { kind: "reason_code", summary: review.reasonCode },
      ],
      candidateArtists:
        i === 1 ? [{ id: ids.artists[0], name: "Blue District", score: null }] : [],
      candidateReleases: [],
      candidateTracks: [],
      candidateEvidenceAvailable: i === 1,
      appliedRules: [review.reasonCode],
      locks: [],
      previousDecisions:
        i === 2
          ? [
              {
                actor: "operator-fixture",
                action: "resolved",
                detail: "Reviewed evidence",
                atMs: Date.UTC(2026, 10, 30, 9),
              },
            ]
          : [],
      availableActions: review.state === "open" ? ["resolved", "rejected"] : [],
    },
  ]),
);

export const accounts = [
  {
    id: ids.accounts[0],
    displayName: "Library administrator",
    status: "active",
    createdAtMillis: Date.UTC(2026, 0, 10),
    activeSessions: 2,
    verifiedContacts: 1,
    passkeys: 1,
    capabilities: [
      "admin_jobs",
      "admin_catalog",
      "admin_storage",
      "admin_reports",
      "admin_accounts",
    ],
  },
  {
    id: ids.accounts[1],
    displayName: "Catalog editor",
    status: "active",
    createdAtMillis: Date.UTC(2026, 2, 4),
    activeSessions: 1,
    verifiedContacts: 1,
    passkeys: 0,
    capabilities: ["admin_catalog"],
  },
  {
    id: ids.accounts[2],
    displayName: "Operations reader",
    status: "active",
    createdAtMillis: Date.UTC(2026, 4, 19),
    activeSessions: 0,
    verifiedContacts: 1,
    passkeys: 0,
    capabilities: ["admin_jobs", "admin_reports"],
  },
  {
    id: ids.accounts[3],
    displayName: "Retired operator",
    status: "disabled",
    createdAtMillis: Date.UTC(2025, 8, 1),
    activeSessions: 0,
    verifiedContacts: 1,
    passkeys: 0,
    capabilities: [],
  },
];

export const sessions = ids.sessions.map((id, i) => ({
  id,
  method: i === 0 ? "passkey" : "magic_link",
  issuedAtMillis: Date.UTC(2026, 10, 29, 7 + i),
  rotateAtMillis: Date.UTC(2026, 10, 30, 19 + i),
  absoluteExpiryMillis: Date.UTC(2026, 11, 6, 7 + i),
  current: i === 0,
}));

export const tokens = ids.tokens.map((id, i) => ({
  id,
  name: i === 0 ? "nightly-backup" : "reporting-script",
  purpose: i === 0 ? "Backup verification" : "Read-only reporting",
  scopes: i === 0 ? ["operations.read", "operations.write"] : ["reporting.read"],
  expiresAtMillis: Date.UTC(2027, 0, 31),
  revoked: i === 1,
  lastUsedAtMillis: i === 0 ? Date.UTC(2026, 10, 30, 6) : null,
}));

export const compatibility = [
  {
    id: ids.compat[0],
    protocol: "subsonic",
    label: "Living room streamer",
    createdAtMillis: Date.UTC(2026, 9, 1),
    lastUsedMillis: Date.UTC(2026, 10, 30, 7),
    revoked: false,
  },
  {
    id: ids.compat[1],
    protocol: "jellyfin",
    label: "TV client",
    createdAtMillis: Date.UTC(2026, 9, 2),
    lastUsedMillis: null,
    revoked: true,
  },
];

export const mailDiagnostics = {
  configured: true,
  state: "healthy",
  degraded: false,
  stale: false,
  staleAfterMs: 3600000,
  lastSuccessAtMillis: 1764550000000,
  lastFailureAtMillis: 1764540000000,
  lastFailureReason: "mail.timeout",
  lastFailureOperation: "sign_in",
};

export const deliveries = [
  {
    id: uuid(1200),
    eventKind: "job.failed",
    severity: "critical",
    summary: "Ingest job failed",
    state: "sent",
    attempts: 1,
    lastErrorClass: null,
    createdAtMs: Date.UTC(2026, 10, 30, 8, 17),
    sentAtMs: Date.UTC(2026, 10, 30, 8, 17, 3),
    channel: "telegram",
    occurrences: 1,
  },
  {
    id: uuid(1201),
    eventKind: "review.opened",
    severity: "warning",
    summary: "3 catalog reviews opened",
    state: "queued",
    attempts: 0,
    lastErrorClass: null,
    createdAtMs: Date.UTC(2026, 10, 30, 9),
    sentAtMs: null,
    channel: "in_app",
    occurrences: 3,
  },
  {
    id: uuid(1202),
    eventKind: "provider.circuit_open",
    severity: "warning",
    summary: "Provider circuit opened",
    state: "failed",
    attempts: 5,
    lastErrorClass: "timeout",
    createdAtMs: Date.UTC(2026, 10, 30, 9, 2),
    sentAtMs: null,
    channel: "email",
    occurrences: 1,
  },
  {
    id: uuid(1203),
    eventKind: "backup.completed",
    severity: "info",
    summary: "Backup verification completed",
    state: "suppressed",
    attempts: 0,
    lastErrorClass: null,
    createdAtMs: Date.UTC(2026, 10, 30, 6),
    sentAtMs: null,
    channel: "telegram",
    occurrences: 1,
  },
];

export const circuits = [
  {
    host: "provider.example",
    consecutiveFailures: 5,
    openedUntilMs: Date.UTC(2026, 10, 30, 12),
  },
  { host: "metadata.example", consecutiveFailures: 0, openedUntilMs: null },
  { host: "artwork.example", consecutiveFailures: 2, openedUntilMs: null },
];

export const notificationsInbox = [
  {
    id: uuid(1300),
    eventKind: "review.opened",
    severity: "warning",
    summary: "3 catalog reviews require attention",
    occurrences: 3,
    createdAtMillis: Date.UTC(2026, 10, 30, 9),
    lastOccurredAtMillis: Date.UTC(2026, 10, 30, 9, 30),
    readAtMillis: null,
  },
  {
    id: uuid(1301),
    eventKind: "job.failed",
    severity: "critical",
    summary: "Ingest job failed",
    occurrences: 1,
    createdAtMillis: Date.UTC(2026, 10, 30, 8, 17),
    lastOccurredAtMillis: null,
    readAtMillis: null,
  },
  {
    id: uuid(1302),
    eventKind: "backup.completed",
    severity: "info",
    summary: "Backup verification completed",
    occurrences: 1,
    createdAtMillis: Date.UTC(2026, 10, 30, 6),
    lastOccurredAtMillis: null,
    readAtMillis: Date.UTC(2026, 10, 30, 7),
  },
];

export const subscriptions = [
  { channel: "in_app", minimumSeverity: "info", enabled: true },
  { channel: "email", minimumSeverity: "critical", enabled: true },
  { channel: "telegram", minimumSeverity: "warning", enabled: false },
];

export const reportCatalog = {
  artists: artists.length,
  systemArtists: 1,
  releases: releases.length,
  tracks: tracks.length,
  memberships: tracks.length,
  playableTracks: 8,
  unknownDurationTracks: 0,
  tracksWithoutPreferredAsset: 0,
  totalDurationMs: tracks.reduce((sum, track) => sum + track.durationMs, 0),
  dictionaryVersion: 1,
  generatedAt: "2026-11-30T15:00:00Z",
};

export const reportMissingReleaseArtwork = {
  items: [
    {
      publicId: ids.releases[0],
      title: releaseTitles[0],
      artist: artistNames[0],
      artistId: ids.artists[0],
      year: 2024,
      releaseKind: "real",
      trackCount: tracks.filter(
        (track) => track.membershipReleaseId === ids.releases[0],
      ).length,
      hasAdditionalArtwork: false,
    },
    {
      publicId: ids.releases[1],
      title: releaseTitles[1],
      artist: artistNames[1],
      artistId: ids.artists[1],
      year: 2023,
      releaseKind: "virtual",
      trackCount: 1,
      hasAdditionalArtwork: true,
    },
  ],
  count: 2,
};

export const reportMissingArtistArtwork = {
  items: [
    {
      publicId: ids.artists[0],
      displayName: artistNames[0],
      kind: "group",
      releaseCount: 2,
      hasAdditionalArtwork: true,
    },
    {
      publicId: ids.artists[1],
      displayName: artistNames[1],
      kind: "person",
      releaseCount: 1,
      hasAdditionalArtwork: false,
    },
  ],
  count: 2,
};

export const reportStorage = {
  volumes: { active: 1, locked: 1, missing: 0 },
  assetsByLifecycle: { available: 6, quarantined: 1, staged: 1, retired: 1 },
  locationsByState: { published: 7, retired: 1 },
  availableBytes: 148_000_000_000,
  retiredLocationBytes: 19_000_000_000,
  dictionaryVersion: 1,
  generatedAt: "2026-11-30T15:00:00Z",
};

export const reportProviders = {
  snapshotsByStatus: { validated: 30, rejected: 2 },
  snapshotsByProvider: { "provider.example": 12, "metadata.example": 20 },
  cacheEntries: 24,
  negativeCacheEntries: 3,
  expiredCacheEntries: 2,
  budgetWindows: 2,
  circuits: 2,
  openCircuits: 1,
  dictionaryVersion: 1,
  generatedAt: "2026-11-30T15:00:00Z",
};

export const reportJobs = {
  byState: { queued: 3, running: 2, succeeded: 2, failed: 1, cancelled: 1 },
  byKind: {
    ingest: 3,
    normalize: 1,
    probe: 1,
    publish: 1,
    report: 1,
    cleanup: 1,
    reconcile: 1,
  },
  recentAttemptOutcomes: { succeeded: 4, failed: 1, cancelled: 1 },
  oldestQueuedAgeMs: 1_800_000,
  retrying: 1,
  failed: 1,
  cancelRequested: 1,
  dictionaryVersion: 1,
  generatedAt: "2026-11-30T15:00:00Z",
};

export const reportQuality = {
  reviewByState: { open: 2, resolved: 1, rejected: 0 },
  openReviewByReason: { required_field_missing: 1, ambiguous_match: 1 },
  openReviews: 2,
  oldestOpenReviewAgeMs: 86_400_000,
  attemptOutcomes24h: { succeeded: 3, failed: 1 },
  effectOutcomes: { published: 5, reused: 2, rejected: 1 },
  assessmentCoverage: "partial",
  dictionaryVersion: 1,
  generatedAt: "2026-11-30T15:00:00Z",
};

const ingestionDays = Array.from({ length: 7 }, (_, i) => {
  const day = new Date(Date.UTC(2026, 10, 24 + i)).toISOString().slice(0, 10);
  return {
    day,
    coverage: i === 6 ? "partial" : "complete",
    metrics: {
      "ingestion.attempts": 2 + i * 3,
      "ingestion.committedEffects": 1 + i * 2,
      "ingestion.assetsCreated": i,
      "ingestion.assetsReused": 1 + i,
      "ingestion.tracksCreated": i,
      "ingestion.tracksReused": 1 + i,
      "ingestion.membershipsAdded": i,
      "ingestion.metadataFieldsUpdated": i * 2,
      "ingestion.reviewCases": i % 3,
    },
  };
});
export const reportIngestion = {
  fromDay: ingestionDays[0].day,
  toDay: ingestionDays[6].day,
  timezone: "UTC",
  dictionaryVersion: 1,
  generatedAt: "2026-11-30T15:00:00Z",
  sourceWatermark: "2026-11-30T14:59:00Z",
  coverage: "partial",
  days: ingestionDays,
  totals: Object.fromEntries(
    Object.keys(ingestionDays[0].metrics).map((key) => [
      key,
      ingestionDays.reduce((sum, day) => sum + day.metrics[key], 0),
    ]),
  ),
};

export const snapshots = [
  {
    id: ids.snapshots[0],
    kind: "catalog",
    generatedAt: "2026-11-30T15:00:00Z",
    dictionaryVersion: 1,
  },
  {
    id: ids.snapshots[1],
    kind: "storage",
    generatedAt: "2026-11-29T15:00:00Z",
    dictionaryVersion: 1,
  },
];

export const snapshotPayload = {
  id: ids.snapshots[0],
  kind: "catalog",
  generatedAt: "2026-11-30T15:00:00Z",
  dictionaryVersion: 1,
  payload: {
    artists: artists.length,
    releases: releases.length,
    tracks: tracks.length,
  },
};

export const qualityAssessment = {
  coverage: "partial",
  id: uuid(1400),
  revision: 3,
  policyRevision: 1,
  metadataScore: 62,
  audioScore: 80,
  combinedScore: 71,
  metadataStatus: "review_required",
  audioStatus: "consistent",
  eligible: false,
  evidenceMask: 15,
  flags: ["required_field_missing"],
  assessedAtMillis: Date.UTC(2026, 10, 29, 12),
};

export const calibration = {
  policyRevision: 1,
  evidenceScope: "synthetic_reference",
  cases: 14,
  passed: 14,
  failures: [],
  automaticUpgrades: 0,
  automaticUpgradeEnabled: false,
};

export const legacyInventory = {
  inventoryVersion: 1,
  fields: [
    {
      legacy: "Id",
      nativeOwnership: "Track identity",
      disposition: "mapped",
      note: "Legacy identifier evidence",
    },
    {
      legacy: "ApiKey",
      nativeOwnership: "none",
      disposition: "excluded",
      note: "Not imported",
    },
    {
      legacy: "PlayedCount",
      nativeOwnership: "listener state",
      disposition: "deferred",
      note: "Not part of Track identity",
    },
  ],
};

export const legacyPreview = {
  schemaVersion: 1,
  rows: 2,
  accepted: [
    {
      legacyId: "legacy-1",
      title: "Tidal Forms",
      albumId: "legacy-album-1",
      fileName: "01.flac",
      durationMs: 240000,
      externalIds: {},
      deferredFields: ["PlayedCount"],
      unknownFields: [],
    },
    {
      legacyId: "legacy-2",
      title: "Low Tide",
      albumId: null,
      fileName: null,
      durationMs: null,
      externalIds: {},
      deferredFields: [],
      unknownFields: [],
    },
  ],
  rejected: [{ index: 2, reasons: ["title is empty"] }],
  hasUnknownFields: false,
  writes: false,
};

export const reconcileReport = {
  rows: 2,
  matched: 1,
  ambiguous: 1,
  unmatched: 0,
  outcomes: [
    {
      legacyId: "legacy-1",
      title: "Tidal Forms",
      status: "matched",
      candidates: [{ trackId: ids.tracks[0], title: "Tidal Forms", score: null }],
    },
    {
      legacyId: "legacy-2",
      title: "Low Tide",
      status: "ambiguous",
      candidates: [
        { trackId: ids.tracks[1], title: "Low Tide", score: null },
        { trackId: ids.tracks[11], title: "Tidal Forms (Live)", score: null },
      ],
    },
  ],
  writes: false,
};

export const artwork = {
  id: ids.artwork,
  revision: 3,
  width: 1000,
  height: 1000,
  sizes: [100, 250, 500],
  basePath: `/api/v1/artworks/${ids.artwork}/3`,
};

export const locks = {
  trackFields: [],
  trackAssetLocked: false,
  release: [],
  artist: [],
};

export const correctionDocument = {
  schemaVersion: 1,
  exportedAtMs: Date.UTC(2026, 10, 30, 15),
  aliases: [],
  decisions: [],
  fieldLocks: [],
  assetLocks: [],
  merges: [],
};

export const importReport = {
  dryRun: true,
  aliases: { created: 0, skipped: 0, conflicts: 0 },
  decisions: { created: 0, skipped: 0, conflicts: 0 },
  fieldLocks: { created: 0, skipped: 0, conflicts: 0 },
  assetLocks: { created: 0, skipped: 0, conflicts: 0 },
  merges: { created: 0, skipped: 0, conflicts: 0 },
};

export const inbound = [
  {
    name: "new-releases",
    kind: "directory",
    size: null,
    modifiedAtMs: Date.UTC(2026, 10, 30, 8),
  },
  {
    name: "import-notes.txt",
    kind: "file",
    size: 1024,
    modifiedAtMs: Date.UTC(2026, 10, 29, 18),
  },
];

export const invitations = [
  {
    id: "6d0f0af0-0000-4000-8000-000000001000",
    accountId: "8ac1c2c0-0000-4000-8000-000000001001",
    displayName: "Listening room",
    accountStatus: "active",
    capabilities: [],
    invitedBy: "Library administrator",
    createdAtMillis: Date.UTC(2026, 10, 30, 10, 12),
    expiresAtMillis: Date.UTC(2026, 11, 7, 10, 12),
    status: "pending",
    signInReady: false,
  },
  {
    id: "6d0f0af0-0000-4000-8000-000000001002",
    accountId: "8ac1c2c0-0000-4000-8000-000000001003",
    displayName: "Metadata reviewer",
    accountStatus: "active",
    capabilities: ["admin_catalog"],
    invitedBy: "Library administrator",
    createdAtMillis: Date.UTC(2026, 10, 28, 9, 4),
    expiresAtMillis: Date.UTC(2026, 11, 5, 9, 4),
    status: "consumed",
    signInReady: true,
  },
];

export const configurationReport = {
  generatedAtMillis: Date.UTC(2026, 11, 12, 18),
  source: "process environment (validated at startup)",
  restartRequired: true,
  sections: [
    {
      key: "server",
      title: "Server and edge",
      values: [
        {
          key: "MELODEE_HTTP_BIND",
          configured: true,
          value: "127.0.0.1:8080",
          secret: false,
        },
        {
          key: "MELODEE_PUBLIC_BASE_URL",
          configured: true,
          value: "https://music.example.test",
          secret: false,
        },
      ],
    },
    {
      key: "mail",
      title: "Authentication mail (SMTP)",
      values: [
        {
          key: "MELODEE_SMTP_HOST",
          configured: true,
          value: "smtp.example.test",
          secret: false,
        },
        {
          key: "MELODEE_SMTP_PASSWORD",
          configured: true,
          value: null,
          secret: true,
          note: "Secret; never exposed.",
        },
      ],
    },
  ],
};

export const doctorReport = {
  generatedAtMillis: Date.UTC(2026, 11, 12, 18),
  overall: "degraded",
  checks: [
    {
      key: "database",
      title: "Database connectivity",
      status: "ok",
      summary: "PostgreSQL accepted a bounded query",
      detail: "pool size 4 / idle 3",
      latencyMs: 2,
    },
    {
      key: "migrations",
      title: "Schema migrations",
      status: "ok",
      summary: "96 applied migration(s); no pending migrations",
    },
    {
      key: "storage",
      title: "Storage volumes",
      status: "warn",
      summary: "2 volume(s); at least one writable volume proves its identity",
      detail: "missing=1, locked=0",
      remediation: "Mount the missing volume or update its status.",
    },
    {
      key: "mail",
      title: "Authentication mail",
      status: "ok",
      summary: "SMTP handshake succeeded",
    },
    {
      key: "compat",
      title: "Compatibility clients",
      status: "not_configured",
      summary: "No OpenSubsonic or Jellyfin credential exists",
      remediation:
        "Create a credential under Users & Access → Compatibility Credentials.",
    },
  ],
};

const mergeSourceArtist = uuid(1200);
const mergeTargetArtist = uuid(1201);
const mergeSourceRelease = uuid(1202);
const mergeTargetRelease = uuid(1203);
const mergeReportId = uuid(1204);

export const artistMergePreview = {
  source: {
    id: mergeSourceArtist,
    name: "Api Artist",
    kind: "group",
    releaseCount: 2,
    trackCreditCount: 12,
  },
  target: {
    id: mergeTargetArtist,
    name: "Target Artist",
    kind: "group",
    releaseCount: 1,
    trackCreditCount: 8,
  },
  sourceReleases: [
    {
      id: mergeSourceRelease,
      title: "Api Album",
      year: 2024,
      releaseKind: "real",
      classification: "studio",
      trackCount: 9,
    },
    {
      id: uuid(1205),
      title: "Api Sessions",
      year: 2025,
      releaseKind: "real",
      classification: "live",
      trackCount: 4,
    },
  ],
  targetReleases: [
    {
      id: mergeTargetRelease,
      title: "Target Album",
      year: 2024,
      releaseKind: "real",
      classification: "studio",
      trackCount: 9,
    },
  ],
  suggestions: [
    { sourceReleaseId: mergeSourceRelease, targetReleaseId: mergeTargetRelease },
    { sourceReleaseId: uuid(1205), targetReleaseId: null },
  ],
};

const mergeCounts = {
  releasesMerged: 1,
  releasesMoved: 1,
  tracksMoved: 0,
  tracksMerged: 9,
  tracksAppended: 4,
  tracksDeduplicated: 0,
  releaseCreditsMoved: 1,
  trackCreditsRewritten: 12,
  aliasesMoved: 2,
  externalIdsMoved: 1,
  favoritesMoved: 3,
  ratingsMoved: 2,
  dislikesMoved: 1,
  pinsMoved: 1,
  relationshipsMoved: 2,
  relationshipsDeduplicated: 1,
  artworkMoved: 2,
  sharesMoved: 0,
  fieldLocksMoved: 1,
  playlistConcertsMoved: 0,
  userStateReferencesMoved: 4,
};

export const artistMergeReport = {
  id: mergeReportId,
  sourceArtistId: mergeSourceArtist,
  sourceArtistName: "Api Artist",
  targetArtistId: mergeTargetArtist,
  targetArtistName: "Target Artist",
  actor: "Library administrator",
  reason: "Duplicate Artist identity confirmed",
  mergedAtMillis: Date.UTC(2026, 11, 12, 21),
  counts: mergeCounts,
  releaseMappings: [
    {
      sourceReleaseId: mergeSourceRelease,
      sourceTitle: "Api Album",
      targetReleaseId: mergeTargetRelease,
      targetTitle: "Target Album",
      mode: "merge",
      tracksMoved: 0,
      tracksMerged: 9,
      tracksAppended: 0,
      tracksDeduplicated: 0,
    },
    {
      sourceReleaseId: uuid(1205),
      sourceTitle: "Api Sessions",
      targetReleaseId: null,
      targetTitle: null,
      mode: "move",
      tracksMoved: 0,
      tracksMerged: 0,
      tracksAppended: 4,
      tracksDeduplicated: 0,
    },
  ],
};

export const artistMergeHistory = [
  {
    id: mergeReportId,
    sourceArtistId: mergeSourceArtist,
    sourceArtistName: "Api Artist",
    targetArtistId: mergeTargetArtist,
    targetArtistName: "Target Artist",
    actor: "Library administrator",
    reason: "Duplicate Artist identity confirmed",
    mergedAtMillis: Date.UTC(2026, 11, 12, 21),
    counts: mergeCounts,
  },
];

export const curationDetail = {
  id: ids.curations[0],
  curationKey: "test-curation",
  title: "Test Curation with a Deliberately Long Editorial Title for Narrow Screens",
  classification: "editorial",
  ordering: "ranked",
  genre: "Progressive Metal",
  period: "1980s",
  market: "Global",
  criteria: "Editorial ranking",
  description: "A deterministic Curation used by the browser fixture.",
  scoringEnabled: true,
  weight: "1.0000",
  state: "active",
  revision: 1,
  updatedAt: "2026-12-24T12:00:00Z",
  sourceId: ids.curationSources[0],
  sourceName: "Test Source",
  activeEditionId: null,
  entryCount: 0,
  targetCount: 0,
  inLibrary: 0,
  partial: 0,
  missing: 0,
  unavailable: 0,
  unresolved: 0,
  ambiguous: 0,
  wanted: 0,
  ignored: 0,
};

export const curationSource = {
  id: ids.curationSources[0],
  sourceKey: "test-source",
  displayName: "Test Source",
  provenanceKind: "editorial",
  canonicalOrigin: "https://example.test",
  weight: "1.0000",
  trustedRefresh: false,
  trustedMaxDeltaPct: 10,
  refreshScheduleId: null,
  lastCheckedAt: null,
  lastSucceededAt: null,
  lastErrorCode: null,
  archived: false,
  revision: 1,
  createdAt: "2026-12-24T12:00:00Z",
  updatedAt: "2026-12-24T12:00:00Z",
};

export const curationPolicy = {
  scopeKind: "instance",
  scopeId: null,
  revision: 1,
  policy: {
    allowCompilations: true,
    allowLive: true,
    allowSoundtracks: true,
    allowBoxSets: false,
    allowVariousArtists: true,
    allowVirtualReleases: false,
    strictCompleteness: false,
  },
};

export const curationReference = {
  id: ids.curationReferences[0],
  artist: "Test Artist",
  title: "Test Release",
  year: 1980,
  releaseKind: "studio",
  disambiguation: null,
  verifiedMissing: true,
  retired: false,
  revision: 1,
  releaseId: null,
  linkState: null,
  preference: "neutral",
  preferenceRevision: 0,
  memberships: [],
  candidates: [],
};

export const curationEntryPage = {
  editionId: ids.curations[0],
  generationId: null,
  total: 10,
  counts: { all: 10, inLibrary: 6, missing: 4, wanted: 1 },
  offset: 0,
  limit: 100,
  entries: Array.from({ length: 10 }, (_, index) => ({
    id: ids.curations[0].replace("1100", String(1200 + index)),
    position: index + 1,
    rank: index + 1,
    tier: null,
    artist: "Fixture Artist " + (index + 1),
    release: "Fixture Release " + (index + 1),
    year: 1980,
    rawExcerpt: "Fixture evidence " + (index + 1),
    referenceId: ids.curationReferences[0],
    releaseId: null,
    matchState: "confirmed",
    status: index < 6 ? "in_library" : "missing",
    preference: index === 9 ? "wanted" : "neutral",
    targetCount: 1,
    scoreMicros: String(100000000 - index * 1000000),
    score: (100 - index).toFixed(6),
    globalRank: null,
    curationCount: 1,
    bestRank: index + 1,
  })),
};

export const curationAcclaimReport = {
  generationId: ids.curations[0],
  profileVersion: "acclaim-v1",
  scoreScope: "global",
  cohortSize: 0,
  total: 0,
  includeBoundaryTies: false,
  items: [],
};

export const curationOverview = {
  activeCurations: 1,
  distinctReleases: 0,
  fullySatisfied: 0,
  outstanding: 0,
  pendingIdentities: 0,
  completedCurations: 0,
  wanted: 0,
};

export const curationMissingReport = { total: 0, rows: [] };
