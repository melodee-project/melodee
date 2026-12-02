import { useState } from "react";
import { useLocation, useParams } from "react-router";
import { Select, TextInput } from "@mantine/core";
import {
  IconAlertTriangle,
  IconPlus,
  IconShieldCheck,
  IconUser,
} from "@tabler/icons-react";
import {
  createArtistAlias,
  getArtistLocks,
  recordMatchDecision,
} from "../../api/endpoints";
import type { Artist, Lock } from "../../api/types";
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
import { Button, LinkButton } from "../../design-system/Button";
import { humanizeToken } from "../../shared/format";

function AliasForm({ artistId, onSaved }: { artistId: string; onSaved: () => void }) {
  const [name, setName] = useState("");
  const [scope, setScope] = useState("");
  const [attempted, setAttempted] = useState(false);
  const mutation = useMutation((input: { name: string; scope: string }) =>
    createArtistAlias(artistId, input.name, input.scope),
  );
  const { notify } = useToast();
  const nameInvalid = name.trim().length === 0;
  const scopeInvalid = scope.trim().length === 0;

  return (
    <div className="stack-sm">
      <div className="form-grid">
        <div className="field">
          <label htmlFor="alias-name">
            Alias name <span className="field-required">*</span>
          </label>
          <TextInput
            id="alias-name"
            value={name}
            onChange={(event) => setName(event.currentTarget.value)}
            maxLength={1000}
            aria-required="true"
            aria-invalid={attempted && nameInvalid ? true : undefined}
          />
          <small>
            Display text asserted for this canonical Artist; 1–1,000 characters.
          </small>
        </div>
        <div className="field">
          <label htmlFor="alias-scope">
            Scope <span className="field-required">*</span>
          </label>
          <TextInput
            id="alias-scope"
            value={scope}
            onChange={(event) => setScope(event.currentTarget.value)}
            placeholder="e.g. musicbrainz"
            maxLength={200}
            aria-required="true"
            aria-invalid={attempted && scopeInvalid ? true : undefined}
          />
          <small>
            A non-empty scope namespace. The API validates the alias; the UI does not
            invent an enum because the contract publishes none.
          </small>
        </div>
      </div>
      {mutation.error ? <MutationError error={mutation.error} /> : null}
      <div className="button-row">
        <Button
          variant="primary"
          icon={<IconPlus size={15} />}
          pending={mutation.pending}
          onClick={async () => {
            setAttempted(true);
            if (nameInvalid || scopeInvalid) return;
            const result = await mutation.run({
              name: name.trim(),
              scope: scope.trim(),
            });
            if (result !== null) {
              notify({
                tone: "success",
                title: "Artist alias created",
                message: "The server accepted the alias.",
              });
              setName("");
              setScope("");
              setAttempted(false);
              onSaved();
            }
          }}
        >
          Create alias
        </Button>
      </div>
      <p className="form-note">
        The pinned API supports alias creation but publishes no complete alias inventory
        or delete operation, so no fabricated alias list is shown here.
      </p>
    </div>
  );
}

function MatchDecisionForm({
  artistId,
  onSaved,
}: {
  artistId: string;
  onSaved: () => void;
}) {
  const [scopeNamespace, setNamespace] = useState("");
  const [scopeValue, setScopeValue] = useState("");
  const [decision, setDecision] = useState<"accept" | "reject">("accept");
  const [evidenceRef, setEvidenceRef] = useState("");
  const [reason, setReason] = useState("");
  const [attempted, setAttempted] = useState(false);
  const mutation = useMutation(
    (input: {
      scopeNamespace: string;
      scopeValue: string;
      decision: "accept" | "reject";
      evidenceRef: string | null;
      reason: string;
    }) =>
      recordMatchDecision({
        ...input,
        subjectKind: "artist",
        subjectId: artistId,
      }),
  );
  const { notify } = useToast();
  const invalid =
    scopeNamespace.trim().length === 0 ||
    scopeValue.trim().length === 0 ||
    reason.trim().length < 3;

  return (
    <div className="stack-sm">
      <div className="form-grid">
        <div className="field">
          <label htmlFor="match-namespace">
            Scope namespace <span className="field-required">*</span>
          </label>
          <TextInput
            id="match-namespace"
            value={scopeNamespace}
            onChange={(event) => setNamespace(event.currentTarget.value)}
            placeholder="e.g. musicbrainz"
          />
        </div>
        <div className="field">
          <label htmlFor="match-value">
            Scope value <span className="field-required">*</span>
          </label>
          <TextInput
            id="match-value"
            value={scopeValue}
            onChange={(event) => setScopeValue(event.currentTarget.value)}
            placeholder="e.g. artist id in that namespace"
          />
        </div>
        <div className="field">
          <label htmlFor="match-decision">
            Decision <span className="field-required">*</span>
          </label>
          <Select
            id="match-decision"
            data={[
              { value: "accept", label: "Accept" },
              { value: "reject", label: "Reject" },
            ]}
            value={decision}
            onChange={(value) => setDecision(value === "reject" ? "reject" : "accept")}
            allowDeselect={false}
          />
        </div>
        <div className="field">
          <label htmlFor="match-evidence">Evidence reference</label>
          <TextInput
            id="match-evidence"
            value={evidenceRef}
            onChange={(event) => setEvidenceRef(event.currentTarget.value)}
            placeholder="Optional evidence reference"
          />
        </div>
        <div className="field" style={{ gridColumn: "1 / -1" }}>
          <label htmlFor="match-reason">
            Reason <span className="field-required">*</span>
          </label>
          <TextInput
            id="match-reason"
            value={reason}
            onChange={(event) => setReason(event.currentTarget.value)}
            maxLength={500}
          />
        </div>
      </div>
      {mutation.error ? <MutationError error={mutation.error} /> : null}
      <div className="button-row">
        <Button
          variant="primary"
          icon={<IconShieldCheck size={15} />}
          pending={mutation.pending}
          onClick={async () => {
            setAttempted(true);
            if (invalid) return;
            const result = await mutation.run({
              scopeNamespace: scopeNamespace.trim(),
              scopeValue: scopeValue.trim(),
              decision,
              evidenceRef: evidenceRef.trim() ? evidenceRef.trim() : null,
              reason: reason.trim(),
            });
            if (result) {
              notify({
                tone: "success",
                title: "Match decision recorded",
                message: `Server decision: ${result.decision}`,
              });
              setScopeValue("");
              setReason("");
              setEvidenceRef("");
              setAttempted(false);
              onSaved();
            }
          }}
        >
          Record match decision
        </Button>
      </div>
      {attempted && invalid ? (
        <Notice tone="warning" title="Required fields are missing">
          Enter a scope namespace, scope value and a reason of at least 3 characters.
          The subject is always this Artist id.
        </Notice>
      ) : null}
      <p className="form-note">
        A match decision is scoped evidence. Accepting it does not automatically merge
        unrelated catalog records.
      </p>
    </div>
  );
}

export function ArtistDetailPage() {
  const { artistId = "" } = useParams();
  const location = useLocation();
  const stateArtist = (location.state as { artist?: Artist } | null)?.artist;
  const [artist] = useState<Artist | null>(
    stateArtist && stateArtist.id === artistId ? stateArtist : null,
  );
  usePageTitle(artist ? `Artist · ${artist.name}` : "Artist detail");
  const capabilities = useCapabilities();
  const catalogDenied = capabilities.check("admin_catalog") === "denied";
  const locks = useApiResource(
    (signal) => getArtistLocks(artistId, signal),
    `artist-locks:${artistId}`,
  );

  return (
    <>
      <PageHeader
        title={artist?.name ?? "Artist detail"}
        eyebrow="Canonical Artist"
        description={<span className="mono">{artistId}</span>}
        actions={
          <>
            <LinkButton to="/library/artists">Back to Artists</LinkButton>
            <LinkButton to={`/corrections/locks/artist/${artistId}`}>Locks</LinkButton>
          </>
        }
      />

      {!artist ? (
        <Notice
          tone="warning"
          icon={<IconAlertTriangle size={16} />}
          title="Artist context is unavailable on a cold deep link"
        >
          The pinned API publishes no dedicated Artist GET operation. Select the Artist
          from the Artists list or global search so the canonical name is passed with
          the route. The identifier below still supports lock operations; the name is
          deliberately not invented.
        </Notice>
      ) : null}

      {catalogDenied ? (
        <Notice tone="warning" title="Catalog administration is restricted">
          The server reports that this account lacks{" "}
          <span className="mono">admin_catalog</span>. Locks, aliases and match
          decisions are disabled; the read-only identity remains visible.
        </Notice>
      ) : null}

      <div className="split">
        <div className="stack">
          <Panel title="Identity" icon={<IconUser size={17} />}>
            <KeyValueList
              items={[
                {
                  term: "Canonical name",
                  value: artist?.name ?? "Unavailable in this deep link",
                },
                {
                  term: "Artist id",
                  value: <span className="mono-block">{artistId}</span>,
                },
                {
                  term: "Kind",
                  value: "Not returned by the Artist list/search schemas",
                },
                { term: "Aliases", value: "Inventory not published by the pinned API" },
              ]}
            />
          </Panel>

          <Panel title="Create alias" icon={<IconPlus size={17} />}>
            {catalogDenied ? (
              <ForbiddenState capability="admin_catalog" retry={locks.reload} />
            ) : (
              <AliasForm artistId={artistId} onSaved={() => undefined} />
            )}
          </Panel>

          <Panel title="Record match decision" icon={<IconShieldCheck size={17} />}>
            {catalogDenied ? (
              <ForbiddenState capability="admin_catalog" retry={locks.reload} />
            ) : (
              <MatchDecisionForm artistId={artistId} onSaved={() => undefined} />
            )}
          </Panel>
        </div>

        <div className="stack">
          <Panel
            title="Field locks"
            icon={<IconShieldCheck size={17} />}
            actions={
              <LinkButton to={`/corrections/locks/artist/${artistId}`}>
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
                      No active Artist field locks were returned.
                    </p>
                  ) : (
                    <div className="stack-sm">
                      {locks.data.map((lock: Lock) => (
                        <div className="row-between" key={lock.field}>
                          <span>
                            <strong>{humanizeToken(lock.field)}</strong>
                            <span className="cell-sub">{lock.value}</span>
                          </span>
                          <StatusPill tone="warning" label="Locked" />
                        </div>
                      ))}
                    </div>
                  )
                ) : null}
              </AsyncBoundary>
            )}
          </Panel>

          <Panel title="Unsupported Artist operations">
            <p className="muted-block">
              No Artist create, rename, delete, relationship-count or complete
              alias-list operation is published in the pinned contract. These controls
              are intentionally absent rather than stubbed.
            </p>
          </Panel>
        </div>
      </div>
    </>
  );
}
