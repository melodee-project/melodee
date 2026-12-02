import { useState } from "react";
import { NavLink, useParams } from "react-router";
import { Select, TextInput } from "@mantine/core";
import { IconCheck, IconDisc, IconPhoto, IconShieldCheck } from "@tabler/icons-react";
import {
  getRelease,
  getReleaseLocks,
  setReleaseClassification,
} from "../../api/endpoints";
import type { Membership } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import {
  PageHeader,
  Panel,
  Notice,
  KeyValueList,
  StatusPill,
} from "../../design-system/layout";
import {
  AsyncBoundary,
  ForbiddenState,
  MutationError,
} from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button, LinkButton } from "../../design-system/Button";
import { humanizeToken } from "../../shared/format";
import { RELEASE_CLASSIFICATIONS } from "../../shared/status";

const MEMBERSHIP_COLUMNS: ReadonlyArray<Column<Membership>> = [
  {
    key: "disc",
    header: "Disc",
    numeric: true,
    render: (membership) => membership.discNumber,
  },
  {
    key: "position",
    header: "Position",
    numeric: true,
    render: (membership) => membership.position,
  },
  {
    key: "title",
    header: "Track",
    render: (membership) => (
      <NavLink to={`/library/tracks/${membership.track.id}`} className="row-strong">
        {membership.displayTitle ?? membership.track.title}
      </NavLink>
    ),
  },
  {
    key: "addition",
    header: "Addition",
    render: (membership) =>
      membership.isAddition ? <StatusPill tone="info" label="Addition" /> : "No",
  },
  {
    key: "id",
    header: "Membership id",
    render: (membership) => <span className="id-cell">{membership.id}</span>,
  },
];

function ClassificationForm({
  releaseId,
  current,
  revision,
  onSaved,
  disabledReason,
}: {
  releaseId: string;
  current: string;
  revision: number;
  onSaved: () => void;
  disabledReason?: string;
}) {
  const [classification, setClassification] = useState(current);
  const [reason, setReason] = useState("");
  const [attempted, setAttempted] = useState(false);
  const mutation = useMutation((input: { classification: string; reason: string }) =>
    setReleaseClassification(releaseId, input.classification, revision, input.reason),
  );
  const { notify } = useToast();
  const unchanged = classification === current;

  return (
    <div className="stack-sm">
      {disabledReason ? (
        <Notice tone="warning" title="Classification is read-only">
          {disabledReason}
        </Notice>
      ) : null}
      <div className="form-grid">
        <div className="field">
          <label htmlFor="classification">
            Classification <span className="field-required">*</span>
          </label>
          <Select
            id="classification"
            data={RELEASE_CLASSIFICATIONS.map((value) => ({
              value,
              label: humanizeToken(value),
            }))}
            value={classification}
            onChange={(value) => setClassification(value ?? current)}
            disabled={Boolean(disabledReason)}
            allowDeselect={false}
          />
          <small>
            The enum is the controlled Release classification. Kind (real/virtual) is a
            separate question and is not edited here.
          </small>
        </div>
        <div className="field">
          <label htmlFor="classification-reason">
            Reason <span className="field-required">*</span>
          </label>
          <TextInput
            id="classification-reason"
            value={reason}
            onChange={(event) => setReason(event.currentTarget.value)}
            maxLength={500}
            disabled={Boolean(disabledReason)}
            aria-required="true"
            aria-invalid={attempted && reason.trim().length < 3 ? true : undefined}
          />
          <small>Recorded with the revision check. Current revision: {revision}.</small>
        </div>
      </div>
      {mutation.error ? (
        <MutationError error={mutation.error} onReRead={onSaved} />
      ) : null}
      <div className="button-row">
        <Button
          variant="primary"
          icon={<IconCheck size={15} />}
          pending={mutation.pending}
          disabled={Boolean(disabledReason) || unchanged}
          onClick={async () => {
            setAttempted(true);
            if (reason.trim().length < 3 || unchanged) return;
            const result = await mutation.run({
              classification,
              reason: reason.trim(),
            });
            if (result) {
              notify({
                tone: "success",
                title: "Release classification updated",
                message: `Server revision ${result.revision}.`,
              });
              setReason("");
              setAttempted(false);
              onSaved();
            }
          }}
        >
          Save classification
        </Button>
        <span className="form-note">
          A stale revision is rejected with 409; this form never overwrites silently.
        </span>
      </div>
    </div>
  );
}

export function ReleaseDetailPage() {
  const { releaseId = "" } = useParams();
  usePageTitle("Release detail");
  const capabilities = useCapabilities();
  const catalogDenied = capabilities.check("admin_catalog") === "denied";
  const release = useApiResource(
    (signal) => getRelease(releaseId, signal),
    `release:${releaseId}`,
  );
  const locks = useApiResource(
    (signal) => getReleaseLocks(releaseId, signal),
    `release-locks:${releaseId}`,
  );

  return (
    <>
      <PageHeader
        title={release.data?.title ?? "Release detail"}
        eyebrow="Canonical Release"
        description={<span className="mono">{releaseId}</span>}
        actions={
          <>
            <LinkButton to="/library/releases">Back to Releases</LinkButton>
            <LinkButton
              to={`/corrections/locks/release/${releaseId}`}
              icon={<IconShieldCheck size={15} />}
            >
              Locks
            </LinkButton>
            <LinkButton
              to={`/library/artwork/release/${releaseId}`}
              icon={<IconPhoto size={15} />}
            >
              Artwork
            </LinkButton>
          </>
        }
      />
      <AsyncBoundary
        status={release.status}
        error={release.error}
        data={release.data}
        onRetry={release.reload}
        forbiddenCapability="catalog read"
        stale={release.stale}
        updatedAt={release.updatedAt}
      >
        {release.data ? (
          <div className="split">
            <div className="stack">
              <Panel title="Release metadata" icon={<IconDisc size={17} />}>
                <KeyValueList
                  items={[
                    { term: "Title", value: <strong>{release.data.title}</strong> },
                    { term: "Main artist", value: release.data.mainArtist.name },
                    {
                      term: "Kind",
                      value: (
                        <StatusPill
                          tone={release.data.kind === "virtual" ? "primary" : "neutral"}
                          label={humanizeToken(release.data.kind)}
                        />
                      ),
                    },
                    {
                      term: "Classification",
                      value: humanizeToken(release.data.classification),
                    },
                    { term: "Original year", value: release.data.originalYear },
                    { term: "Revision", value: release.data.revision },
                    {
                      term: "Release id",
                      value: <span className="mono-block">{release.data.id}</span>,
                    },
                  ]}
                />
                <p className="muted-block" style={{ marginTop: 10 }}>
                  Original year is stable canonical metadata. Codec and bitrate belong
                  to physical assets, not to the Release.
                </p>
              </Panel>

              <Panel title="Classification" icon={<IconCheck size={17} />}>
                <ClassificationForm
                  key={`${release.data.revision}:${release.data.classification}`}
                  releaseId={releaseId}
                  current={release.data.classification}
                  revision={release.data.revision}
                  disabledReason={
                    catalogDenied
                      ? "The server reports that this account lacks admin_catalog."
                      : undefined
                  }
                  onSaved={release.reload}
                />
              </Panel>

              <Panel title="Track memberships" icon={<IconDisc size={17} />} flush>
                <DataTable
                  rows={release.data.tracks}
                  columns={MEMBERSHIP_COLUMNS}
                  rowKey={(membership) => membership.id}
                  caption="Ordered Track memberships returned with the Release"
                  minWidth={760}
                  empty={
                    <div className="empty">No Track memberships were returned.</div>
                  }
                />
              </Panel>
            </div>

            <div className="stack">
              <Panel
                title="Active locks"
                icon={<IconShieldCheck size={17} />}
                actions={
                  <LinkButton to={`/corrections/locks/release/${releaseId}`}>
                    Manage
                  </LinkButton>
                }
              >
                {catalogDenied ? (
                  <ForbiddenState capability="admin_catalog" retry={locks.reload} />
                ) : (
                  <AsyncBoundary
                    status={locks.status}
                    error={locks.error}
                    data={locks.data}
                    onRetry={locks.reload}
                    forbiddenCapability="admin_catalog"
                  >
                    {locks.data ? (
                      locks.data.length === 0 ? (
                        <p className="muted-block">
                          No active Release field locks were returned.
                        </p>
                      ) : (
                        <KeyValueList
                          items={locks.data.map((lock) => ({
                            term: humanizeToken(lock.field),
                            value: lock.value,
                          }))}
                        />
                      )
                    ) : null}
                  </AsyncBoundary>
                )}
              </Panel>

              <Panel title="Release classification semantics">
                <p className="muted-block">
                  Classification is revisioned. The server rejects a stale revision; the
                  UI then re-reads the current value and asks the operator to compare
                  before submitting again. No automatic overwrite is performed.
                </p>
              </Panel>
            </div>
          </div>
        ) : null}
      </AsyncBoundary>
    </>
  );
}
