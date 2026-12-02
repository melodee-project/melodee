import { resetOneTimeTokenCaptureForTests, takeOneTimeToken } from "./one-time-token";

/** Magic-link confirmation keeps its original named helper for clarity. */
export function takeConfirmToken(): string | null {
  return takeOneTimeToken("token");
}

/** Test isolation only: simulate a new document load. */
export function resetConfirmTokenCaptureForTests(): void {
  resetOneTimeTokenCaptureForTests();
}
