import { useParams } from "react-router";
import {
  IconAlertTriangle,
  IconDisc,
  IconRefresh,
  IconShieldCheck,
} from "@tabler/icons-react";
import { getQualityCalibration, getTrack, getTrackQuality } from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import {
  PageHeader,
  Panel,
  Notice,
  KeyValueList,
  StatusPill,
} from "../../design-system/layout";
import { AsyncBoundary, ForbiddenState } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";
import { formatDateTime, humanizeToken } from "../../shared/format";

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
            <Notice tone="warning" title="Per-Track reassessment is not available">
              <p>
                The pinned OpenAPI publishes{" "}
                <span className="mono">adminReassessQuality</span> with an opaque{" "}
                <span className="mono">{"{type: object}"}</span> request body and no
                query parameters. The committed implementation instead accepts{" "}
                <span className="mono">?limit=</span> and rewrites a bounded batch of
                stale assessments across Tracks.
              </p>
              <p>
                No per-Track reassessment or global batch action is exposed here.
                Enabling it requires a contract correction that documents the scope and
                bounds. No score is fabricated in the meantime.
              </p>
            </Notice>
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
