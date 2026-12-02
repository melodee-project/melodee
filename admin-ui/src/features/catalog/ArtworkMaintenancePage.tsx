import { useState } from "react";
import { IconAlertTriangle, IconPhoto, IconRefresh } from "@tabler/icons-react";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import {
  PageHeader,
  Panel,
  Notice,
  StatusPill,
  KeyValueList,
} from "../../design-system/layout";
import { ForbiddenState } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";

export function ArtworkMaintenancePage() {
  usePageTitle("Artwork Maintenance");
  const capabilities = useCapabilities();
  const catalogDenied = capabilities.check("admin_catalog") === "denied";
  const [keepRevisions, setKeepRevisions] = useState(2);
  const [maxBytes, setMaxBytes] = useState(1_000_000_000);

  return (
    <>
      <PageHeader
        title="Artwork Maintenance"
        description="Scoped derivative maintenance. These operations are gated because the pinned contract publishes an opaque request object without bounds or safe preview semantics."
        actions={
          <LinkButton to="/library/artwork/maintenance">Back to maintenance</LinkButton>
        }
      />
      <Notice
        tone="warning"
        icon={<IconAlertTriangle size={18} />}
        title="Maintenance actions are disabled"
      >
        <p>
          <span className="mono">adminPruneArtwork</span> and{" "}
          <span className="mono">adminPruneArtworkCache</span> publish only{" "}
          <span className="mono">{"{type: object}"}</span> request bodies. The committed
          implementation accepts <span className="mono">keepRevisions</span> and{" "}
          <span className="mono">maxBytes</span>, but the contract does not publish
          their bounds, effect, or a dry-run. The UI therefore does not send a
          destructive maintenance request.
        </p>
        <p>
          Required before enablement: published request schemas with bounds, retention
          semantics and preview evidence. See{" "}
          <span className="mono">design/evidence/implementation/contract-gaps.md</span>.
        </p>
      </Notice>
      <div className="split">
        <Panel title="Derivative retention" icon={<IconPhoto size={17} />}>
          <div className="form-grid">
            <div className="field">
              <label htmlFor="keep-revisions">Keep revisions</label>
              <input
                id="keep-revisions"
                type="number"
                value={keepRevisions}
                min={1}
                max={20}
                onChange={(event) => setKeepRevisions(Number(event.target.value))}
                disabled
                style={{
                  minHeight: 36,
                  border: "1px solid var(--border-control)",
                  borderRadius: 6,
                  padding: "6px 8px",
                  background: "var(--surface-alt)",
                  color: "var(--muted)",
                }}
              />
              <small>
                Implementation default is 2, but the pinned contract does not confirm
                bounds.
              </small>
            </div>
            <div className="field">
              <label htmlFor="max-bytes">Cache budget (bytes)</label>
              <input
                id="max-bytes"
                type="number"
                value={maxBytes}
                min={0}
                onChange={(event) => setMaxBytes(Number(event.target.value))}
                disabled
                style={{
                  minHeight: 36,
                  border: "1px solid var(--border-control)",
                  borderRadius: 6,
                  padding: "6px 8px",
                  background: "var(--surface-alt)",
                  color: "var(--muted)",
                }}
              />
              <small>No runtime cache measurement endpoint is published.</small>
            </div>
          </div>
          <div className="button-row" style={{ marginTop: 8 }}>
            <Button disabled title="Pinned request schema is opaque">
              Prune derivatives (disabled)
            </Button>
            <Button disabled title="Pinned request schema is opaque">
              Prune cache (disabled)
            </Button>
          </div>
        </Panel>
        <div className="stack">
          <Panel title="Why this is gated">
            <KeyValueList
              items={[
                { term: "Operation", value: "adminPruneArtwork" },
                { term: "Operation", value: "adminPruneArtworkCache" },
                {
                  term: "Documented request",
                  value: "application/json {type: object}",
                },
                { term: "Documented success", value: "No published success body" },
                { term: "Dry run", value: "Not published" },
                {
                  term: "Current UI state",
                  value: <StatusPill tone="warning" label="Unavailable" />,
                },
              ]}
            />
            <p className="muted-block">
              Catalog identity is never deleted by artwork pruning. The UI shows an
              explicit unavailable state rather than sending a guessed destructive
              request.
            </p>
          </Panel>
          <Panel title="Safe alternative">
            <p className="muted-block">
              Upload or fetch artwork from a selected owner. No global cache maintenance
              is available until the contract is corrected.
            </p>
            <LinkButton to="/library/tracks">Choose a Track</LinkButton>
          </Panel>
          {catalogDenied ? <ForbiddenState capability="admin_catalog" /> : null}
          <Button
            icon={<IconRefresh size={14} />}
            onClick={() => window.location.reload()}
          >
            Re-read this page
          </Button>
        </div>
      </div>
    </>
  );
}
