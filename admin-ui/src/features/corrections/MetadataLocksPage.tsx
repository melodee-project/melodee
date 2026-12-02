import { useParams } from "react-router";
import { IconLock } from "@tabler/icons-react";
import {
  getArtistLocks,
  getReleaseLocks,
  getTrackLocks,
  lockTrackAsset,
  releaseArtistLock,
  releaseReleaseLock,
  releaseTrackAsset,
  releaseTrackLock,
  setArtistLock,
  setReleaseLock,
  setTrackLock,
} from "../../api/endpoints";
import type { Lock } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { PageHeader, Panel, Notice } from "../../design-system/layout";
import { AsyncBoundary, ForbiddenState } from "../../design-system/AsyncBoundary";
import { LinkButton } from "../../design-system/Button";
import { LockManager, LOCK_FIELDS, type LockEntityKind } from "./LockManager";

function isLockEntityKind(value: string | undefined): value is LockEntityKind {
  return value === "track" || value === "release" || value === "artist";
}

export function MetadataLocksPage() {
  const params = useParams();
  const entityKind = params.entityKind;
  const entityId = params.entityId ?? "";
  const kind: LockEntityKind = isLockEntityKind(entityKind) ? entityKind : "track";
  usePageTitle("Metadata & asset locks");
  const capabilities = useCapabilities();
  const catalogDenied = capabilities.check("admin_catalog") === "denied";

  const resource = useApiResource(async (signal) => {
    if (!isLockEntityKind(entityKind))
      return { locks: [] as Lock[], assetLocked: false };
    if (entityKind === "track") {
      const value = await getTrackLocks(entityId, signal);
      return { locks: value.fields, assetLocked: value.assetLocked };
    }
    if (entityKind === "release") {
      return { locks: await getReleaseLocks(entityId, signal), assetLocked: false };
    }
    return { locks: await getArtistLocks(entityId, signal), assetLocked: false };
  }, `locks:${entityKind}:${entityId}`);

  if (!isLockEntityKind(entityKind)) {
    return (
      <>
        <PageHeader title="Metadata & asset locks" />
        <Notice tone="danger" title="Unsupported lock subject">
          The route accepts only <span className="mono">track</span>,{" "}
          <span className="mono">release</span> or <span className="mono">artist</span>{" "}
          as the lock subject. No supported field set exists for “
          {entityKind ?? "unknown"}”.
        </Notice>
      </>
    );
  }

  const disabledReason = catalogDenied
    ? "The server reports that this account lacks admin_catalog. Lock mutations are disabled; the server remains authoritative."
    : undefined;

  return (
    <>
      <PageHeader
        title="Metadata & asset locks"
        description={`Protect curated values on one ${kind}. Only the field names supported by the server are offered; unknown field names are never sent.`}
        actions={
          <>
            {kind === "track" ? (
              <LinkButton to={`/library/tracks/${entityId}`}>Open Track</LinkButton>
            ) : null}
            {kind === "release" ? (
              <LinkButton to={`/library/releases/${entityId}`}>Open Release</LinkButton>
            ) : null}
            {kind === "artist" ? (
              <LinkButton to={`/library/artists/${entityId}`}>Open Artist</LinkButton>
            ) : null}
          </>
        }
      />
      <Notice tone="info" icon={<IconLock size={16} />} title="Supported lock fields">
        {kind}: <span className="mono">{LOCK_FIELDS[kind].join(", ")}</span>. A lock
        protects an explicit value from automated reconciliation; it does not freeze the
        whole record.
      </Notice>
      <AsyncBoundary
        status={resource.status}
        error={resource.error}
        data={resource.data}
        onRetry={resource.reload}
        forbiddenCapability="admin_catalog"
        stale={resource.stale}
        updatedAt={resource.updatedAt}
      >
        {resource.data ? (
          resource.status === "forbidden" ? (
            <ForbiddenState capability="admin_catalog" retry={resource.reload} />
          ) : (
            <LockManager
              entityKind={kind}
              entityId={entityId}
              locks={resource.data.locks}
              assetLocked={resource.data.assetLocked}
              disabledReason={disabledReason}
              onSet={async (field, value, reason) => {
                if (kind === "track")
                  await setTrackLock(entityId, field, value, reason);
                else if (kind === "release")
                  await setReleaseLock(entityId, field, value, reason);
                else await setArtistLock(entityId, field, value, reason);
              }}
              onRelease={async (field) => {
                if (kind === "track") await releaseTrackLock(entityId, field);
                else if (kind === "release") await releaseReleaseLock(entityId, field);
                else await releaseArtistLock(entityId, field);
              }}
              onLockAsset={
                kind === "track"
                  ? async (reason) => {
                      await lockTrackAsset(entityId, reason);
                    }
                  : undefined
              }
              onReleaseAsset={
                kind === "track"
                  ? async () => {
                      await releaseTrackAsset(entityId);
                    }
                  : undefined
              }
              onChanged={resource.reload}
            />
          )
        ) : null}
      </AsyncBoundary>
      <Panel title="Entity" icon={<IconLock size={17} />}>
        <dl className="kv">
          <dt>Subject</dt>
          <dd>{kind}</dd>
          <dt>Identifier</dt>
          <dd className="mono-value">{entityId}</dd>
        </dl>
      </Panel>
    </>
  );
}
