const T = "cdab8924-0000-4000-8000-000000000100";
const A = "9b571248-0000-4000-8000-000000000200";
const R = "69029b6c-0000-4000-8000-000000000300";
const V = "36ae2490-0000-4000-8000-000000000400";
const AS = "0459adb4-0000-4000-8000-000000000500";
const J = "d20536d8-0000-4000-8000-000000000600";
const RV = "6d5c4920-0000-4000-8000-000000000800";
const AC = "3b07d244-0000-4000-8000-000000000900";
const TK = "500857c0-0000-4000-8000-000000000960";
const SN = "ac5dd994-0000-4000-8000-000000000980";
const SC = "9fb0bffc-0000-4000-8000-000000000700";
const MG = "f19dfaf3-0000-4000-8000-000000000995";

export const ROUTES = [
  ["overview", "/"],
  ["search", "/search?q=tidal"],
  ["tracks", "/library/tracks"],
  ["track-detail", `/library/tracks/${T}`],
  ["track-quality", `/library/tracks/${T}/quality`],
  ["artists", "/library/artists"],
  ["artist-merges", "/library/artist-merges"],
  ["artist-detail", `/library/artists/${A}`],
  ["releases", "/library/releases"],
  ["virtual-releases", "/library/releases/virtual"],
  ["release-detail", `/library/releases/${R}`],
  ["reviews", "/corrections/reviews"],
  ["review-detail", `/corrections/reviews/${RV}`],
  ["metadata-locks", `/corrections/locks/track/${T}`],
  ["merge-track", `/corrections/merge?source=${T}`],
  ["split-merge", `/corrections/split?mergeId=${MG}`],
  ["correction-transfer", "/corrections/transfer"],
  ["artwork", `/library/artwork/track/${T}`],
  ["artwork-prune", "/library/artwork/maintenance"],
  ["inbound", "/ingest/inbound"],
  ["enqueue-ingest", "/ingest/new"],
  ["enqueue-normalize", "/ingest/normalize"],
  ["jobs", "/operations/jobs"],
  ["job-detail", `/operations/jobs/${J}`],
  ["cancel-job", `/operations/jobs/${J}?action=cancel`],
  ["job-controls", "/operations/job-controls"],
  ["schedules", "/operations/schedules"],
  ["schedule-editor", "/operations/schedules/new"],
  ["schedule-edit-existing", `/operations/schedules/${SC}`],
  ["retire-schedule", `/operations/schedules/${SC}?action=retire`],
  ["storage-volumes", "/storage/volumes"],
  ["volume-editor", `/storage/volumes/${V}`],
  ["storage-assets", "/storage/assets"],
  ["asset-detail", `/storage/assets/${AS}`],
  ["move-asset", `/storage/assets/${AS}?action=move`],
  ["quarantine-asset", `/storage/assets/${AS}?action=quarantine`],
  ["report-catalog", "/reports/catalog"],
  ["report-releases-missing-artwork", "/reports/releases/missing-artwork"],
  ["report-artists-missing-artwork", "/reports/artists/missing-artwork"],
  ["report-ingestion", "/reports/ingestion"],
  ["report-storage", "/reports/storage"],
  ["report-quality", "/reports/quality"],
  ["report-providers", "/reports/providers"],
  ["report-jobs", "/reports/jobs"],
  ["report-snapshots", "/reports/snapshots"],
  ["report-snapshot-detail", `/reports/snapshots/${SN}`],
  ["accounts", "/access/accounts"],
  ["account-detail", `/access/accounts/${AC}`],
  ["account-action", `/access/accounts/${AC}?action=disable`],
  ["devices", "/access/devices"],
  ["session-revoke", "/access/devices?action=revoke-all"],
  ["automation-credentials", "/integrations/automation"],
  ["automation-issue", "/integrations/automation/new"],
  ["credential-revoke", `/integrations/credentials/${TK}?action=revoke`],
  ["compat-credentials", "/access/compatibility"],
  ["provider-circuits", "/integrations/providers"],
  ["notifications", "/system/notifications"],
  ["notification-test", "/system/notifications?action=test"],
  ["notification-preferences", "/settings/notifications"],
  ["legacy", "/system/legacy"],
  ["legacy-reconcile", "/system/legacy/reconcile"],
  ["system", "/system/status"],
  ["system-configuration", "/system/configuration"],
  ["system-doctor", "/system/doctor"],
  ["appearance", "/settings/appearance"],
];

export const RESPONSIVE = [
  ["overview", "/"],
  ["tracks", "/library/tracks"],
  ["job-detail", `/operations/jobs/${J}`],
  ["reports", "/reports/ingestion"],
  ["accounts", "/access/accounts"],
  ["merge", `/corrections/merge?source=${T}`],
];
