import { useState, type FormEvent } from "react";
import { Link } from "react-router";
import { Checkbox, NumberInput, Select, TextInput } from "@mantine/core";
import { IconArrowLeft, IconClock, IconPlus } from "@tabler/icons-react";
import {
  createAdminCurationSource,
  createJobSchedule,
  getAdminCurationPolicy,
  listAdminCurationSources,
  listJobSchedules,
  previewAdminCurationPolicy,
  setAdminCurationPolicy,
} from "../../api/endpoints";
import type {
  CurationPolicy,
  CurationSource,
  CurationSourceCreate,
} from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { usePageTitle } from "../../shared/usePageTitle";
import { formatDateTime, parseTimestamp } from "../../shared/format";
import { PageHeader, Panel, StatusPill } from "../../design-system/layout";
import { AsyncBoundary, MutationError } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";
import { DataTable, type Column } from "../../design-system/DataTable";

const PROVENANCE = [
  { value: "editorial", label: "Editorial" },
  { value: "award", label: "Award" },
  { value: "community", label: "Community" },
  { value: "aggregate", label: "Aggregate" },
  { value: "commercial", label: "Commercial" },
  { value: "personal", label: "Personal" },
];

const HOURS_MS = 60 * 60 * 1000;

const POLICY_FIELDS: ReadonlyArray<{
  key: keyof CurationPolicy["policy"];
  label: string;
}> = [
  { key: "allowCompilations", label: "Allow compilation Releases" },
  { key: "allowLive", label: "Allow live Releases" },
  { key: "allowSoundtracks", label: "Allow soundtrack Releases" },
  { key: "allowBoxSets", label: "Allow box sets" },
  { key: "allowVariousArtists", label: "Allow various Artists" },
  { key: "allowVirtualReleases", label: "Allow virtual Releases" },
  { key: "strictCompleteness", label: "Require strict completeness" },
];

function PolicyForm({
  policy,
  onSaved,
}: {
  policy: CurationPolicy;
  onSaved: () => void;
}) {
  const [values, setValues] = useState<CurationPolicy["policy"]>(policy.policy);
  const save = useMutation(setAdminCurationPolicy);
  const preview = useMutation(previewAdminCurationPolicy);
  return (
    <div className="stack-sm">
      {POLICY_FIELDS.map((field) => (
        <Checkbox
          key={field.key}
          label={field.label}
          checked={values[field.key]}
          onChange={(event) =>
            setValues((current) => ({
              ...current,
              [field.key]: event.currentTarget.checked,
            }))
          }
        />
      ))}
      <div className="dialog-actions">
        <Button
          compact
          pending={preview.pending}
          onClick={() => {
            void preview.run({
              scopeKind: policy.scopeKind,
              scopeId: policy.scopeId,
              policy: values,
              expectedRevision: policy.revision,
            });
          }}
        >
          Preview impact
        </Button>
        <Button
          compact
          variant="primary"
          pending={save.pending}
          onClick={() => {
            void (async () => {
              const result = await save.run({
                scopeKind: policy.scopeKind,
                scopeId: policy.scopeId,
                policy: values,
                expectedRevision: policy.revision,
              });
              if (result) onSaved();
            })();
          }}
        >
          Save policy
        </Button>
      </div>
      <MutationError error={save.error} title="Policy not saved" />
      <MutationError error={preview.error} title="Impact preview failed" />
      {preview.result ? (
        <div className="curation-policy-preview">
          <strong>{preview.result.changed} targets change state.</strong>
          <div className="muted-block">
            Current: {preview.result.current.inLibrary} in library,{" "}
            {preview.result.current.partial} partial, {preview.result.current.missing}{" "}
            missing. Proposed: {preview.result.proposed.inLibrary} in library,{" "}
            {preview.result.proposed.partial} partial, {preview.result.proposed.missing}{" "}
            missing.
          </div>
        </div>
      ) : null}
    </div>
  );
}

function PolicyEditor() {
  const policy = useApiResource(
    (signal) => getAdminCurationPolicy({}, signal),
    "curation-policy-instance",
  );
  return (
    <AsyncBoundary
      status={policy.status}
      error={policy.error}
      data={policy.data}
      onRetry={policy.reload}
      forbiddenCapability="admin_catalog"
      loadingLabel="Loading qualification policy"
    >
      {policy.data ? (
        <PolicyForm
          key={policy.data.revision}
          policy={policy.data}
          onSaved={policy.reload}
        />
      ) : null}
    </AsyncBoundary>
  );
}

export function CurationSourcesPage() {
  usePageTitle("Curations · Sources");
  const [sourceKey, setSourceKey] = useState("");
  const [displayName, setDisplayName] = useState("");
  const [provenance, setProvenance] = useState("editorial");
  const [canonicalOrigin, setCanonicalOrigin] = useState("");
  const [weight, setWeight] = useState("1.0000");
  const [trusted, setTrusted] = useState(false);
  const [trustedDelta, setTrustedDelta] = useState<number>(10);
  const [scheduleId, setScheduleId] = useState<string | null>(null);

  const sources = useApiResource(
    (signal) => listAdminCurationSources(signal),
    "curation-sources",
  );
  const schedules = useApiResource(
    (signal) => listJobSchedules(signal),
    "curation-refresh-schedules",
  );
  const create = useMutation(createAdminCurationSource);
  const createSchedule = useMutation(createJobSchedule);

  const refreshSchedules = (schedules.data ?? []).filter(
    (schedule) => schedule.kind === "curation_refresh_check",
  );

  const submit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const body: CurationSourceCreate = {
      sourceKey: sourceKey.trim(),
      displayName: displayName.trim(),
      provenanceKind: provenance,
      canonicalOrigin: canonicalOrigin.trim() || null,
      weight,
      trustedRefresh: trusted,
      trustedMaxDeltaPct: trustedDelta,
      refreshScheduleId: scheduleId,
    };
    const result = await create.run(body);
    if (result) {
      setSourceKey("");
      setDisplayName("");
      setCanonicalOrigin("");
      sources.reload();
    }
  };

  const addSchedule = async () => {
    const intervalMs = 6 * HOURS_MS;
    const result = await createSchedule.run({
      kind: "curation_refresh_check",
      intervalMs,
      nextRunAtMillis: Date.now() + intervalMs,
      overlapPolicy: "coalesce",
    });
    if (result) {
      setScheduleId(result.id);
      schedules.reload();
    }
  };

  const columns: ReadonlyArray<Column<CurationSource>> = [
    {
      key: "name",
      header: "Source",
      render: (source) => (
        <div>
          <strong>{source.displayName}</strong>
          <div className="muted-block">
            <span className="mono-value">{source.sourceKey}</span>
          </div>
        </div>
      ),
    },
    {
      key: "provenance",
      header: "Provenance",
      render: (source) => source.provenanceKind,
    },
    {
      key: "weight",
      header: "Weight",
      numeric: true,
      render: (source) => source.weight,
    },
    {
      key: "trusted",
      header: "Trusted refresh",
      render: (source) =>
        source.archived ? (
          <StatusPill tone="neutral" label="Archived" />
        ) : source.trustedRefresh ? (
          <StatusPill tone="success" label={`≤ ${source.trustedMaxDeltaPct}%`} />
        ) : (
          <StatusPill tone="neutral" label="Review" />
        ),
    },
    {
      key: "schedule",
      header: "Schedule",
      render: (source) =>
        source.refreshScheduleId ? (
          <Link to="/operations/schedules">
            <span className="mono-value">{source.refreshScheduleId.slice(0, 8)}</span>
          </Link>
        ) : (
          "Not scheduled"
        ),
    },
    {
      key: "checked",
      header: "Last checked",
      render: (source) =>
        source.lastCheckedAt
          ? formatDateTime(parseTimestamp(source.lastCheckedAt))
          : "—",
    },
  ];

  return (
    <>
      <PageHeader
        eyebrow="Library · Curations"
        title="Curation sources"
        description="Source weights, trusted-refresh limits and refresh schedules. A source's weight multiplies each Curation contribution; nothing here changes stored score totals retroactively."
        actions={
          <LinkButton to="/library/curations" icon={<IconArrowLeft size={15} />}>
            Curations
          </LinkButton>
        }
      />
      <div className="grid2">
        <Panel title="Create a source" icon={<IconPlus size={16} />}>
          <form
            className="curation-source-form"
            onSubmit={(event) => void submit(event)}
          >
            <TextInput
              label="Source key"
              value={sourceKey}
              onChange={(event) => setSourceKey(event.currentTarget.value)}
              placeholder="digitaldreamdoor"
              required
            />
            <TextInput
              label="Display name"
              value={displayName}
              onChange={(event) => setDisplayName(event.currentTarget.value)}
              placeholder="Digital Dream Door"
              required
            />
            <Select
              label="Provenance"
              value={provenance}
              data={PROVENANCE}
              onChange={(value) => setProvenance(value ?? "editorial")}
            />
            <TextInput
              label="Canonical origin"
              value={canonicalOrigin}
              onChange={(event) => setCanonicalOrigin(event.currentTarget.value)}
              placeholder="https://example.org"
            />
            <TextInput
              label="Weight"
              value={weight}
              onChange={(event) => setWeight(event.currentTarget.value)}
              placeholder="1.0000"
            />
            <Checkbox
              label="Trusted refresh inside delta limits"
              checked={trusted}
              onChange={(event) => setTrusted(event.currentTarget.checked)}
            />
            <NumberInput
              label="Trusted delta percent"
              value={trustedDelta}
              min={0}
              max={100}
              onChange={(value) =>
                setTrustedDelta(typeof value === "number" ? value : 10)
              }
            />
            <div>
              <Select
                label="Refresh schedule"
                value={scheduleId}
                data={refreshSchedules.map((schedule) => ({
                  value: schedule.id,
                  label: `${schedule.intervalMs / HOURS_MS}h · ${schedule.enabled ? "enabled" : "disabled"}`,
                }))}
                onChange={setScheduleId}
                placeholder="Not scheduled"
                clearable
              />
              <Button
                compact
                variant="secondary"
                icon={<IconClock size={14} />}
                pending={createSchedule.pending}
                onClick={() => void addSchedule()}
                style={{ marginTop: 6 }}
              >
                Create 6-hour refresh schedule
              </Button>
            </div>
            <MutationError error={create.error} title="Source not created" />
            <MutationError error={createSchedule.error} title="Schedule not created" />
            <div className="dialog-actions">
              <Button type="submit" variant="primary" pending={create.pending}>
                Create source
              </Button>
            </div>
          </form>
        </Panel>
        <Panel title="How sources score">
          <p className="muted-block">
            Source and Curation weights are exact four-decimal values. An Acclaim
            contribution is recomputed for the active generation; changing a weight
            requires a recalculation request before totals change.
          </p>
          <p className="muted-block">
            Trusted refresh is opt-in. A change outside the size, ordering, format or
            rank-delta limits returns to review rather than replacing the active
            edition. Scheduled checks are coalesced and cancellable through the existing
            jobs surface.
          </p>
          <Link to="/operations/schedules">Open job schedules</Link>
        </Panel>
      </div>
      <AsyncBoundary
        status={sources.status}
        error={sources.error}
        data={sources.data}
        onRetry={sources.reload}
        forbiddenCapability="admin_catalog"
        loadingLabel="Loading Curation sources"
        isEmpty={sources.data?.length === 0}
        emptyTitle="No Curation sources"
        emptyBody="Create a source before importing a Curation."
      >
        {sources.data ? (
          <Panel title="Sources" flush>
            <DataTable
              rows={sources.data}
              columns={columns}
              rowKey={(row) => row.id}
              caption="Curation sources"
              rowLabel={(row) => row.displayName}
            />
          </Panel>
        ) : null}
      </AsyncBoundary>
      <Panel title="Qualification policy">
        <p className="muted-block">
          Instance policy applies to every Curation that has no source or Curation
          override. Preview first; saving changes classification rules, not stored
          Acclaim scores.
        </p>
        <PolicyEditor />
      </Panel>
    </>
  );
}
