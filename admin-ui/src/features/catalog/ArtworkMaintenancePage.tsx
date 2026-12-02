import { useState } from "react";
import { NumberInput } from "@mantine/core";
import { IconPhoto, IconRefresh } from "@tabler/icons-react";
import { pruneArtwork, pruneArtworkCache } from "../../api/endpoints";
import { useMutation } from "../../shared/useMutation";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import { PageHeader, Panel, Notice, KeyValueList } from "../../design-system/layout";
import { ForbiddenState, MutationError } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import { formatBytes, formatCount } from "../../shared/format";

export function ArtworkMaintenancePage() {
  usePageTitle("Artwork Maintenance");
  const capabilities = useCapabilities();
  const catalogDenied = capabilities.check("admin_catalog") === "denied";
  const { notify } = useToast();
  const [keepRevisions, setKeepRevisions] = useState(2);
  const [maxBytes, setMaxBytes] = useState(1_000_000_000);
  const [action, setAction] = useState<"prune" | "cache" | null>(null);
  const [result, setResult] = useState<
    | { kind: "prune"; removed: number; filesRemoved: number; keepRevisions: number }
    | {
        kind: "cache";
        maxBytes: number;
        beforeBytes: number;
        afterBytes: number;
        removedVariants: number;
        filesRemoved: number;
      }
    | null
  >(null);

  const prune = useMutation((value: number) => pruneArtwork(value));
  const cache = useMutation((value: number) => pruneArtworkCache(value));

  const close = () => {
    setAction(null);
    prune.reset();
    cache.reset();
  };

  return (
    <>
      <PageHeader
        title="Artwork Maintenance"
        description="Bounded derivative maintenance. The API publishes explicit request bounds and returns the applied result; the browser never assumes a destructive action succeeded."
        actions={<LinkButton to="/library/tracks">Choose an owner</LinkButton>}
      />

      {catalogDenied ? (
        <ForbiddenState capability="admin_catalog" />
      ) : (
        <div className="split">
          <div className="stack">
            <Panel title="Derivative retention" icon={<IconPhoto size={17} />}>
              <div className="form-grid">
                <div className="field">
                  <label htmlFor="keep-revisions">Keep revisions per owner</label>
                  <NumberInput
                    id="keep-revisions"
                    value={keepRevisions}
                    min={0}
                    max={100}
                    onChange={(value) =>
                      setKeepRevisions(typeof value === "number" ? value : 0)
                    }
                  />
                  <small>
                    Contract range 0–100; default 2. Only retired derivative revisions
                    older than the retained window are pruned. Current revisions and
                    catalog identities are never deleted.
                  </small>
                </div>
              </div>
              <div className="button-row">
                <Button onClick={() => setAction("prune")}>
                  Review derivative prune
                </Button>
              </div>
            </Panel>

            <Panel title="Derivative cache budget">
              <div className="form-grid">
                <div className="field">
                  <label htmlFor="max-bytes">Maximum derivative-cache bytes</label>
                  <NumberInput
                    id="max-bytes"
                    value={maxBytes}
                    min={0}
                    thousandSeparator=","
                    onChange={(value) =>
                      setMaxBytes(typeof value === "number" ? value : 0)
                    }
                  />
                  <small>
                    Contract minimum 0. The server deletes retired derivatives until the
                    measured cache fits, and returns the before/after bytes.
                  </small>
                </div>
              </div>
              <div className="button-row">
                <Button onClick={() => setAction("cache")}>Review cache prune</Button>
              </div>
            </Panel>

            {prune.error ? (
              <MutationError error={prune.error} onReRead={() => undefined} />
            ) : null}
            {cache.error ? (
              <MutationError error={cache.error} onReRead={() => undefined} />
            ) : null}
          </div>

          <div className="stack">
            <Panel title="Last applied result" icon={<IconRefresh size={17} />}>
              {result === null ? (
                <p className="muted-block">
                  No maintenance action has completed in this session. Results come from
                  the API response, not an optimistic client update.
                </p>
              ) : result.kind === "prune" ? (
                <KeyValueList
                  items={[
                    { term: "Operation", value: "adminPruneArtwork" },
                    { term: "Keep revisions", value: result.keepRevisions },
                    {
                      term: "Derivative rows removed",
                      value: formatCount(result.removed),
                    },
                    { term: "Files removed", value: formatCount(result.filesRemoved) },
                  ]}
                />
              ) : (
                <KeyValueList
                  items={[
                    { term: "Operation", value: "adminPruneArtworkCache" },
                    { term: "Budget", value: formatBytes(result.maxBytes) },
                    { term: "Before", value: formatBytes(result.beforeBytes) },
                    { term: "After", value: formatBytes(result.afterBytes) },
                    {
                      term: "Variants removed",
                      value: formatCount(result.removedVariants),
                    },
                    { term: "Files removed", value: formatCount(result.filesRemoved) },
                  ]}
                />
              )}
            </Panel>
            <Notice tone="info" title="Scope and safety">
              <p>
                These operations affect derivative files only. They never delete a
                canonical Artist, Release, Track or artwork source row, and they never
                cross owner boundaries.
              </p>
              <p>
                Validation failure, forbidden access and operation failure are shown by
                the form; no placeholder reports success.
              </p>
            </Notice>
            <Panel title="Owner inspection">
              <p className="muted-block">
                Open an Artist, Release or Track artwork page to inspect the original
                and its derivatives through the bounded owner-artwork read.
              </p>
            </Panel>
          </div>
        </div>
      )}

      <ConfirmDialog
        opened={action === "prune"}
        title="Prune retired artwork derivatives?"
        intro="The server retains the source artwork and the current revision; only retired derivative rows outside the retention window are removed. This cannot be undone through the UI."
        entity={{ label: "Keep revisions", value: String(keepRevisions) }}
        confirmLabel="Prune derivatives"
        pending={prune.pending}
        error={prune.error}
        onCancel={close}
        onConfirm={async () => {
          const value = await prune.run(keepRevisions);
          if (value) {
            setResult({
              kind: "prune",
              keepRevisions: value.keepRevisions,
              removed: value.removed,
              filesRemoved: value.filesRemoved,
            });
            notify({
              tone: "success",
              title: "Derivative prune applied",
              message: `${value.removed} rows removed.`,
            });
            setAction(null);
          }
        }}
        onResolveConflict={() => undefined}
      />

      <ConfirmDialog
        opened={action === "cache"}
        title="Prune the derivative cache to budget?"
        intro="The server deletes retired derivative variants until the measured cache fits the budget. Current revisions are protected."
        entity={{ label: "Budget", value: formatBytes(maxBytes) }}
        confirmLabel="Prune cache"
        pending={cache.pending}
        error={cache.error}
        onCancel={close}
        onConfirm={async () => {
          const value = await cache.run(maxBytes);
          if (value) {
            setResult({
              kind: "cache",
              maxBytes: value.maxBytes,
              beforeBytes: value.beforeBytes,
              afterBytes: value.afterBytes,
              removedVariants: value.removedVariants,
              filesRemoved: value.filesRemoved,
            });
            notify({
              tone: "success",
              title: "Cache prune applied",
              message: `${value.removedVariants} variants removed.`,
            });
            setAction(null);
          }
        }}
        onResolveConflict={() => undefined}
      />
    </>
  );
}
