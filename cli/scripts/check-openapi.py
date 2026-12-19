#!/usr/bin/env python3
"""Validate the vendored native API OpenAPI contract and its drift pin."""
import hashlib
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ARTIFACT = ROOT / "contracts/openapi/v1/openapi.json"
PROVENANCE = ROOT / "contracts/openapi/PROVENANCE.json"
EXPECTED_MAJOR = 1
REQUIRED_OPERATIONS = {
    "healthz",
    "getOpenApi",
    "getCapabilities",
    "listArtists",
    "listReleases",
    "getRelease",
    "listTracks",
    "getTrack",
    "getFavorite",
    "setFavorite",
    "removeFavorite",
    "listFavorites",
    "search",
    "startDeviceAuthorization",
    "pollDeviceToken",
    "selfRevokeAutomationToken",
    "adminReportCatalog",
    "adminReportIngestion",
    "adminReportStorage",
    "adminReportJobs",
    "adminReportProviders",
    "adminReportQuality",
    "adminListReportSnapshots",
    "adminCaptureReportSnapshot",
    "adminGetReportSnapshot",
    "adminListJobControls",
    "adminUpdateJobControl",
    "adminListJobSchedules",
    "adminCreateJobSchedule",
    "adminRunDueJobSchedules",
    "adminUpdateJobSchedule",
    "adminDeleteJobSchedule",
    "adminGetJob",
    "adminCancelJob",
    "adminJobEvents",
    "adminUpdateJobProgress",
    "adminRetryJob",
    "adminListStorageVolumes",
    "adminUpdateStorageVolume",
    "adminMoveAsset",
    "adminEnqueueStorageMove",
    "adminQuarantineAsset",
    "adminReleaseAssetQuarantine",
    "adminListReviews",
    "adminResolveReview",
    "adminTrackLocks",
    "adminSetTrackLock",
    "adminReleaseTrackLock",
    "adminLockTrackAsset",
    "adminReleaseTrackAsset",
    "adminMergeTrack",
    "adminSplitMerge",
    "adminSetPreferredAsset",
    "adminTrackQuality",
    "adminCreateArtistAlias",
    "adminSetReleaseClassification",
    "adminExportCorrections",
    "adminImportCorrections",
    "adminLegacyTrackFields",
    "adminLegacyPreview",
    "adminLegacyReconcile",
    "adminQualityCalibration",
    "adminReassessQuality",
    "adminRecordMatchDecision",
    "adminListProviderCircuits",
    "adminResetProviderCircuit",
    "adminPruneArtwork",
    "adminPruneArtworkCache",
    "adminUploadArtwork",
    "adminFetchProviderArtwork",
    "getArtworkVariant",
    "enqueueIngest",
    "enqueueNormalize",
    "listMqlFields",
    "validateMql",
    "executeMql",
    "listPlaylists",
    "createPlaylist",
    "getPlaylist",
    "updatePlaylist",
    "retirePlaylist",
    "addPlaylistEntry",
    "movePlaylistEntry",
    "removePlaylistEntry",
    "reorderPlaylist",
    "importPlaylist",
    "exportPlaylist",
    "getTrackListenerState",
    "setTrackRating",
    "clearTrackRating",
    "setTrackDislike",
    "clearTrackDislike",
    "getListenerPreferences",
    "setListenerPreferences",
    "listGenres",
    "autoplayCandidates",
    "exportUserState",
    "previewUserStateImport",
    "applyUserStateImport",
    "listUserStateImports",
    "getUserStateImport",
    "enqueueUserStateImportJob",
    "listUnresolvedReferences",
    "resolveUnresolvedReference",
    "listListeningHistory",
    "listRecentlyPlayed",
    "listeningStatistics",
    "listShares",
    "createShare",
    "revokeShare",
    "getSharedView",
    "streamSharedTrack",
    "listAdminAccounts",
    "getAdminAccount",
    "setAdminAccountStatus",
    "grantAdminAccountCapability",
    "revokeAdminAccountCapability",
    "revokeAdminAccountSessions",
    "adminListJobs",
    "adminListStorageAssets",
    "adminBrowseInbound",
    "adminGetReview",
    "adminListNotifications",
    "adminTestNotification",
    "getMetrics",
    "setTrackGenres",
}


def fail(message):
    raise ValueError(message)


def main():
    if len(sys.argv) != 1:
        print("usage: check-openapi.py", file=sys.stderr)
        return 2
    if not PROVENANCE.is_file():
        fail("contracts/openapi/PROVENANCE.json is missing; run `make contracts-generate`")
    provenance = json.loads(PROVENANCE.read_text(encoding="utf-8"))
    expected_sha256 = provenance.get("artifactSha256")
    expected_version = provenance.get("contractVersion")
    surface = provenance.get("surface") or {}
    expected_paths = surface.get("paths")
    expected_operations = surface.get("operations")
    expected_admin = surface.get("administrativeOperations")
    expected_schemas = surface.get("schemas")
    bytes_ = ARTIFACT.read_bytes()
    digest = hashlib.sha256(bytes_).hexdigest()
    if digest != expected_sha256:
        fail(f"vendored artifact SHA-256 drifted: {digest}")
    document = json.loads(bytes_)
    if document.get("openapi") != "3.1.0":
        fail("artifact is not OpenAPI 3.1.0")
    version = document.get("info", {}).get("version")
    if version != expected_version:
        fail(f"unexpected contract version {version!r}")
    raw_major = document.get("x-melodee-api-major")
    try:
        major = int(str(raw_major).strip().lstrip("vV").split(".")[0])
    except ValueError:
        major = None
    if major != EXPECTED_MAJOR:
        fail(f"URL-major marker is not 1: {raw_major!r}")
    schemes = document.get("components", {}).get("securitySchemes", {})
    if schemes.get("bearerAuth", {}).get("scheme") != "bearer":
        fail("bearerAuth security scheme is missing or not bearer")
    paths = document.get("paths")
    if not isinstance(paths, dict) or not paths:
        fail("artifact has no paths")
    operations = {}
    for path, item in paths.items():
        if path != "/healthz" and not path.startswith("/api/v1/"):
            fail(f"path outside the versioned namespace: {path}")
        for method, operation in item.items():
            if method not in {"get", "put", "post", "delete", "patch"}:
                continue
            operation_id = operation.get("operationId")
            if not operation_id:
                fail(f"{method.upper()} {path} has no operationId")
            if operation_id in operations:
                fail(f"duplicate operationId {operation_id}")
            operations[operation_id] = (method.upper(), path)
            if not operation.get("responses"):
                fail(f"{operation_id} has no responses")
    admin_count = 0
    for path, item in paths.items():
        for method, operation in item.items():
            if method in {"get", "put", "post", "delete", "patch"} and (
                operation.get("tags") or [""]
            )[0] == "admin":
                admin_count += 1
    schemas = document.get("components", {}).get("schemas", {})
    if len(paths) != expected_paths:
        fail(f"expected {expected_paths} paths, found {len(paths)}")
    if len(operations) != expected_operations:
        fail(f"expected {expected_operations} operations, found {len(operations)}")
    if admin_count != expected_admin:
        fail(f"expected {expected_admin} admin operations, found {admin_count}")
    if len(schemas) != expected_schemas:
        fail(f"expected {expected_schemas} schemas, found {len(schemas)}")
    missing = sorted(REQUIRED_OPERATIONS - set(operations))
    if missing:
        fail(f"missing required operations: {', '.join(missing)}")
    if "/api/v1/openapi.json" not in paths:
        fail("artifact is not served by the API")
    scopes = (
        document.get("components", {})
        .get("schemas", {})
        .get("AutomationScope", {})
        .get("enum", [])
    )
    if scopes != [
        "catalog.read",
        "catalog.favorite.write",
        "playback.report",
        "reporting.read",
        "operations.read",
        "operations.write",
        "catalog.admin.read",
        "catalog.admin.write",
        "providers.read",
        "providers.write",
        "listener.read",
        "listener.write",
    ]:
        fail(f"automation scope enum drifted: {scopes!r}")
    ingestion_report = document["paths"]["/api/v1/admin/reports/ingestion"]["get"]
    report_params = {p["name"] for p in ingestion_report.get("parameters", [])}
    if report_params != {"format", "fromMillis", "toMillis", "timezone"}:
        fail(f"ingestion report parameters drifted: {sorted(report_params)}")
    upload = document["paths"]["/api/v1/admin/artworks/{owner_kind}/{owner_id}"]["post"]
    upload_types = set(upload.get("requestBody", {}).get("content", {}))
    if upload_types != {"image/jpeg", "image/png", "image/webp"}:
        fail(f"artwork upload media types drifted: {sorted(upload_types)}")
    variant = document["paths"]["/api/v1/artworks/{artwork_id}/{revision}/{size}"]["get"]
    variant_params = {p["name"]: p for p in variant.get("parameters", [])}
    if variant_params["revision"]["schema"].get("type") != "integer":
        fail("artwork variant revision is not an integer")
    if variant_params["size"]["schema"].get("enum") != [100, 250, 500]:
        fail("artwork variant sizes drifted")
    if "image/jpeg" not in variant.get("responses", {}).get("200", {}).get("content", {}):
        fail("artwork variant is not published as image/jpeg")
    print(
        f"OpenAPI 3.1 contract {version}, major {EXPECTED_MAJOR}, "
        f"{len(paths)} paths, {len(operations)} operations "
        f"({admin_count} admin, {len(schemas)} schemas), sha256 {digest[:16]}…"
    )
    print("RESULT: PASS")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as exc:  # noqa: BLE001 - gate reports the exact failure
        print(f"RESULT: FAIL: {exc}")
        sys.exit(1)
