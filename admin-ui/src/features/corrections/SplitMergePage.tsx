import { useState } from "react";
import { useSearchParams } from "react-router";
import { TextInput } from "@mantine/core";
import { IconAlertTriangle, IconArrowsExchange, IconCheck } from "@tabler/icons-react";
import { splitMerge } from "../../api/endpoints";
import { useMutation } from "../../shared/useMutation";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import { PageHeader, Panel, Notice } from "../../design-system/layout";
import { MutationError } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";

export function SplitMergePage() {
  usePageTitle("Reverse a Track merge");
  const [params] = useSearchParams();
  const mergeId = params.get("mergeId") ?? "";
  const capabilities = useCapabilities();
  const catalogDenied = capabilities.check("admin_catalog") === "denied";
  const [reason, setReason] = useState("");
  const [phrase, setPhrase] = useState("");
  const [attempted, setAttempted] = useState(false);
  const [succeeded, setSucceeded] = useState(false);
  const mutation = useMutation((input: { reason: string }) =>
    splitMerge(mergeId, input.reason),
  );
  const { notify } = useToast();
  const requiredPhrase = mergeId ? `SPLIT ${mergeId.slice(0, 8)}` : "";
  const invalid = !mergeId || reason.trim().length < 3 || phrase !== requiredPhrase;

  return (
    <>
      <PageHeader
        title="Reverse a Track merge"
        description="Use an existing audited merge journal to request a split. The journal identity is required; no merge journal list endpoint is published."
        actions={<LinkButton to="/corrections/merge">Merge Tracks</LinkButton>}
      />
      {!mergeId ? (
        <Notice
          tone="warning"
          icon={<IconAlertTriangle size={16} />}
          title="A merge journal id is required"
        >
          Open this workflow from a completed merge or from correction evidence using{" "}
          <span className="mono">?mergeId=&lt;id&gt;</span>. The UI cannot browse merge
          journals because the pinned API publishes no list operation.
        </Notice>
      ) : null}
      <div className="split">
        <Panel title="Split confirmation" icon={<IconArrowsExchange size={17} />}>
          <Notice tone="warning" title="Journal contents cannot be previewed">
            The pinned contract has no operation that returns a merge journal. This
            screen shows the supplied journal id, requires a reason and a typed
            confirmation, and does not claim the resulting catalog state beyond the
            server response.
          </Notice>
          <div className="field">
            <label htmlFor="split-merge-id">Merge journal id</label>
            <TextInput id="split-merge-id" value={mergeId} readOnly />
          </div>
          <div className="field">
            <label htmlFor="split-reason">
              Reason <span className="field-required">*</span>
            </label>
            <TextInput
              id="split-reason"
              value={reason}
              onChange={(event) => setReason(event.currentTarget.value)}
              maxLength={500}
              disabled={Boolean(catalogDenied)}
              aria-required="true"
              aria-invalid={attempted && reason.trim().length < 3 ? true : undefined}
            />
            <small>Recorded with the split audit event; 3–500 characters.</small>
          </div>
          <div className="field">
            <label htmlFor="split-phrase">
              Type <span className="mono">{requiredPhrase || "SPLIT …"}</span> to
              confirm
            </label>
            <TextInput
              id="split-phrase"
              value={phrase}
              onChange={(event) => setPhrase(event.currentTarget.value)}
              autoComplete="off"
              spellCheck={false}
              disabled={Boolean(catalogDenied)}
              aria-required="true"
              aria-invalid={attempted && phrase !== requiredPhrase ? true : undefined}
            />
          </div>
          {mutation.error ? (
            <MutationError error={mutation.error} onReRead={() => undefined} />
          ) : null}
          {succeeded ? (
            <Notice
              tone="success"
              icon={<IconCheck size={16} />}
              title="Split accepted by the server"
            >
              The server returned success for the split request. This screen does not
              infer the restored catalog state; re-read affected Tracks and correction
              evidence.
            </Notice>
          ) : null}
          <div className="button-row" style={{ marginTop: 12 }}>
            <Button
              variant="danger"
              pending={mutation.pending}
              disabled={Boolean(catalogDenied) || succeeded}
              onClick={async () => {
                setAttempted(true);
                if (invalid) return;
                const result = await mutation.run({ reason: reason.trim() });
                if (result !== null) {
                  setSucceeded(true);
                  notify({
                    tone: "success",
                    title: "Split request accepted",
                    message: "Re-read affected records to confirm the result.",
                  });
                }
              }}
            >
              Request split
            </Button>
            <LinkButton to="/corrections/transfer">Correction transfer</LinkButton>
          </div>
        </Panel>
        <Panel title="Guard rails">
          <p className="muted-block">
            A split is allowed only with a known merge journal. The UI does not accept
            arbitrary Track pairs, does not replay merges from a correction export, and
            does not manufacture a successful reversal when the server reports a
            conflict.
          </p>
          <p className="muted-block">
            Correction export/import protects canonical identity; merge journals are not
            replayed by import.
          </p>
        </Panel>
      </div>
    </>
  );
}
