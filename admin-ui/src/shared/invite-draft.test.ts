import { afterEach, describe, expect, it } from "vitest";
import { clearInviteDraft, readInviteDraft, saveInviteDraft } from "./invite-draft";

const KEY = "melodee.admin.account-invite.draft";

afterEach(() => {
  window.sessionStorage.clear();
});

describe("account invitation draft", () => {
  it("round-trips only the non-secret form values until explicitly cleared", () => {
    saveInviteDraft({
      displayName: "MeloAmp listener",
      capabilities: ["admin_catalog"],
      expiresInHours: "24",
    });
    expect(readInviteDraft()).toEqual({
      displayName: "MeloAmp listener",
      capabilities: ["admin_catalog"],
      expiresInHours: "24",
    });
    // A second render (React StrictMode) must still see the same draft.
    expect(readInviteDraft()).toEqual({
      displayName: "MeloAmp listener",
      capabilities: ["admin_catalog"],
      expiresInHours: "24",
    });
    clearInviteDraft();
    expect(readInviteDraft()).toBeNull();
  });

  it("discards a draft without the explicit handoff marker", () => {
    window.sessionStorage.setItem(
      KEY,
      JSON.stringify({
        displayName: "MeloAmp listener",
        capabilities: [],
        expiresInHours: "168",
      }),
    );
    expect(readInviteDraft()).toBeNull();
    clearInviteDraft();
    expect(window.sessionStorage.getItem(KEY)).toBeNull();
  });

  it("drops unknown capabilities and rejects an unknown lifetime", () => {
    window.sessionStorage.setItem(
      KEY,
      JSON.stringify({
        handoff: true,
        displayName: "MeloAmp listener",
        capabilities: ["admin_catalog", "not_a_capability"],
        expiresInHours: "168",
      }),
    );
    expect(readInviteDraft()?.capabilities).toEqual(["admin_catalog"]);

    window.sessionStorage.setItem(
      KEY,
      JSON.stringify({
        handoff: true,
        displayName: "MeloAmp listener",
        capabilities: [],
        expiresInHours: "1",
      }),
    );
    expect(readInviteDraft()).toBeNull();
  });

  it("rejects a display name that exceeds the server bound", () => {
    window.sessionStorage.setItem(
      KEY,
      JSON.stringify({
        handoff: true,
        displayName: "x".repeat(201),
        capabilities: [],
        expiresInHours: "168",
      }),
    );
    expect(readInviteDraft()).toBeNull();
  });

  it("clears a draft explicitly", () => {
    saveInviteDraft({
      displayName: "MeloAmp listener",
      capabilities: [],
      expiresInHours: "720",
    });
    clearInviteDraft();
    expect(window.sessionStorage.getItem(KEY)).toBeNull();
  });
});
