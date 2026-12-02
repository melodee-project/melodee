import { useState } from "react";
import { useParams } from "react-router";
import { NumberInput } from "@mantine/core";
import {
  IconAlertTriangle,
  IconDisc,
  IconRefresh,
  IconShieldCheck,
} from "@tabler/icons-react";
import {
  getQualityCalibration,
  getTrack,
  getTrackQuality,
  reassessQuality,
} from "../../api/endpoints";
import type { ReassessResult } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useToast } from "../../design-system/Toast";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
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
import { Button, LinkButton } from "../../design-system/Button";
import { formatCount, formatDateTime, humanizeToken } from "../../shared/format";

function ReassessPanel({ onReassessed }: { onReassessed: () => void }) {
  const capabilities = useCapabilities();
  const catalogDenied = capabilities.check("admin_catalog") === "denied";
  const [limit, setLimit] = useState(100);
  const [result, setResult] = useState<ReassessResult | null>(null);
  const mutation = useMutation((value: number) => reassessQuality(value));
  const { notify } = useToast();
  return (
    <div className="stack-sm">
      <Notice tone="info" title="Bounded batch reassessment">
        The published contract accepts <span className="mono">?limit=</span> (1–1000)
        and rewrites stale assessments across Tracks. It is not a per-Track score editor
        and never fabricates a missing score.
      </Notice>
      <div className="field">
        <label htmlFor="reassess-limit">Maximum assessments</label>
        <NumberInput
          id="reassess-limit"
          value={limit}
          min={1}
          max={1000}
          onChange={(value) => setLimit(typeof value === "number" ? value : 100)}
        />
      </div>
      {mutation.error ? (
        <MutationError error={mutation.error} onReRead={onReassessed} />
      ) : null}
      {result ? (
        <KeyValueList
          items={[
            { term: "Scanned", value: formatCount(result.scanned) },
            { term: "Reassessed", value: formatCount(result.reassessed) },
            { term: "Failed", value: formatCount(result.failed) },
          ]}
        />
      ) : null}
      <div className="button-row">
        <Button
          variant="primary"
          icon={<IconShieldCheck size={15} />}
          pending={mutation.pending}
          disabled={catalogDenied}
          onClick={async () => {
            const value = await mutation.run(limit);
            if (value) {
              setResult(value);
              notify({
                tone: "success",
                title: "Reassessment reported",
                message: `${value.reassessed} assessments rewritten.`,
              });
              onReassessed();
            }
          }}
        >
          Reassess stale assessments
        </Button>
        <span className="form-note">
          The server reports scanned/reassessed/failed counts; no client-side score is
          computed.
        </span>
      </div>
    </div>
  );
}

export function TrackQualityPage() {
  const { trackId = "" } = useParams();
  usePageTitle("Track Quality");
  const capabilities = useCapabilities();
  const catalogDenied = capabilities.check("admin_catalog") === "denied";
  const track = useApiResource(
    (signal) => getTrack(trackId, signal),
    `quality-track:${trackId}`,
  );
  const assessment = useApiResource(
    (signal) => getTrackQuality(trackId, signal),
    `quality-assessment:${trackId}`,
  );
  const calibration = useApiResource(
    (signal) => getQualityCalibration(signal),
    "quality-calibration",
  );

  return (
    <>
      <PageHeader
        title={track.data ? `Track Quality · ${track.data.title}` : "Track Quality"}
        eyebrow="MQS assessment"
        description={<span className="mono">{trackId}</span>}
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={() => {
                track.reload();
                assessment.reload();
                calibration.reload();
              }}
            >
              Refresh
            </Button>
            <LinkButton to={`/library/tracks/${trackId}`}>Back to Track</LinkButton>
            <LinkButton to="/reports/quality">Quality report</LinkButton>
          </>
        }
      />

      <div className="split">
        <div className="stack">
          <Panel title="Assessment" icon={<IconDisc size={17} />}>
            {catalogDenied ? (
              <ForbiddenState capability="admin_catalog" retry={assessment.reload} />
            ) : (
              <AsyncBoundary
                status={assessment.status}
                error={assessment.error}
                data={assessment.data}
                onRetry={assessment.reload}
                forbiddenCapability="admin_catalog"
                stale={assessment.stale}
                updatedAt={assessment.updatedAt}
              >
                {assessment.data ? (
                  <>
                    <KeyValueList
                      items={[
                        { term: "Coverage", value: assessment.data.coverage },
                        {
                          term: "Metadata status",
                          value: assessment.data.metadataStatus
                            ? humanizeToken(assessment.data.metadataStatus)
                            : "Not assessed",
                        },
                        {
                          term: "Audio status",
                          value: assessment.data.audioStatus
                            ? humanizeToken(assessment.data.audioStatus)
                            : "Not assessed",
                        },
                        {
                          term: "Metadata score",
                          value: assessment.data.metadataScore ?? "—",
                        },
                        {
                          term: "Audio score",
                          value: assessment.data.audioScore ?? "—",
                        },
                        {
                          term: "Combined score",
                          value: assessment.data.combinedScore ?? "—",
                        },
                        {
                          term: "Eligible",
                          value:
                            assessment.data.eligible === null ? (
                              "Unknown"
                            ) : assessment.data.eligible ? (
                              <StatusPill tone="success" label="Eligible" />
                            ) : (
                              <StatusPill tone="warning" label="Not eligible" />
                            ),
                        },
                        {
                          term: "Policy revision",
                          value: assessment.data.policyRevision ?? "—",
                        },
                        {
                          term: "Assessment revision",
                          value: assessment.data.revision ?? "—",
                        },
                        {
                          term: "Evidence mask",
                          value: assessment.data.evidenceMask ?? "—",
                        },
                        {
                          term: "Assessed at",
                          value: assessment.data.assessedAtMillis
                            ? formatDateTime(assessment.data.assessedAtMillis)
                            : "—",
                        },
                      ]}
                    />
                    <div className="section-title">Flags</div>
                    {assessment.data.flags.length === 0 ? (
                      <p className="muted-block">No assessment flags were returned.</p>
                    ) : (
                      <div className="button-row">
                        {assessment.data.flags.map((flag) => (
                          <span className="status warning" key={flag}>
                            {humanizeToken(flag)}
                          </span>
                        ))}
                      </div>
                    )}
                    <p className="muted-block" style={{ marginTop: 10 }}>
                      Missing coverage is shown as unknown, never as a zero score.
                      Scores are not recomputed by the UI.
                    </p>
                  </>
                ) : null}
              </AsyncBoundary>
            )}
          </Panel>

          <Panel title="Reassessment" icon={<IconShieldCheck size={17} />}>
            <ReassessPanel onReassessed={assessment.reload} />
          </Panel>
        </div>

        <div className="stack">
          <Panel title="Reference calibration" icon={<IconShieldCheck size={17} />}>
            <AsyncBoundary
              status={calibration.status}
              error={calibration.error}
              data={calibration.data}
              onRetry={calibration.reload}
              forbiddenCapability="admin_catalog"
            >
              {calibration.data ? (
                <>
                  <KeyValueList
                    items={[
                      { term: "Evidence scope", value: calibration.data.evidenceScope },
                      {
                        term: "Policy revision",
                        value: calibration.data.policyRevision,
                      },
                      { term: "Cases", value: calibration.data.cases },
                      { term: "Passed", value: calibration.data.passed },
                      { term: "Failures", value: calibration.data.failures.length },
                      {
                        term: "Automatic upgrades",
                        value: calibration.data.automaticUpgrades,
                      },
                      {
                        term: "Auto upgrade enabled",
                        value: calibration.data.automaticUpgradeEnabled ? "Yes" : "No",
                      },
                    ]}
                  />
                  {calibration.data.failures.length > 0 ? (
                    <Notice
                      tone="danger"
                      icon={<IconAlertTriangle size={16} />}
                      title="Calibration failures"
                    >
                      <ul style={{ margin: 0, paddingLeft: 18 }}>
                        {calibration.data.failures.map((failure) => (
                          <li key={failure}>{failure}</li>
                        ))}
                      </ul>
                    </Notice>
                  ) : null}
                  <p className="muted-block">
                    These are deterministic synthetic reference cases, not production
                    media calibration. Report the evidence scope exactly as returned.
                  </p>
                </>
              ) : null}
            </AsyncBoundary>
          </Panel>

          <Panel title="Related">
            <div className="stack-sm">
              <LinkButton to={`/corrections/locks/track/${trackId}`}>
                Metadata & asset locks
              </LinkButton>
              <LinkButton to={`/corrections/merge?source=${trackId}`}>
                Merge this Track
              </LinkButton>
              <LinkButton to="/reports/quality">Quality coverage report</LinkButton>
            </div>
          </Panel>
        </div>
      </div>
    </>
  );
}
