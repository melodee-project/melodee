import { describe, expect, it } from "vitest";
import {
  assetStatus,
  circuitStatus,
  deliveryStatus,
  jobStatus,
  reviewStatus,
  volumeStatus,
} from "./status";

describe("status mapping", () => {
  it("maps documented job states to the approved text and tone", () => {
    expect(jobStatus("succeeded")).toMatchObject({
      tone: "success",
      label: "Completed",
    });
    expect(jobStatus("failed")).toMatchObject({ tone: "danger", label: "Failed" });
    expect(jobStatus("queued")).toMatchObject({ tone: "neutral", label: "Queued" });
    expect(jobStatus("running").tone).toBe("info");
  });

  it("keeps cancellation requested distinct from terminal cancellation", () => {
    const status = jobStatus("running", true);
    expect(status.tone).toBe("warning");
    expect(status.label).toContain("cancellation requested");
    expect(status.tooltip).toContain("not terminal");
  });

  it("renders an unknown server state neutrally with the actual value", () => {
    const status = jobStatus("paused_by_new_server");
    expect(status.tone).toBe("neutral");
    expect(status.label).toBe("paused_by_new_server");
    expect(status.tooltip).toContain("Unrecognized server state");
  });

  it("maps review, volume, asset and delivery states", () => {
    expect(reviewStatus("open").tone).toBe("warning");
    expect(reviewStatus("resolved").tone).toBe("success");
    expect(volumeStatus("missing").tone).toBe("danger");
    expect(assetStatus("quarantined").tone).toBe("danger");
    expect(deliveryStatus("suppressed").tone).toBe("neutral");
  });

  it("derives circuit state only from the returned open-until instant", () => {
    const now = 1_000;
    expect(circuitStatus(null, now).tone).toBe("success");
    expect(circuitStatus(2_000, now).tone).toBe("danger");
    expect(circuitStatus(500, now).tone).toBe("warning");
  });
});
