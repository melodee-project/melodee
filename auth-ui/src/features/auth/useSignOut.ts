import { useCallback, useRef, useState } from "react";
import { useNavigate } from "react-router";
import { useSession } from "../session/useSession";

export interface SignOutState {
  busy: boolean;
  error: string | null;
  signOut: () => Promise<void>;
}

export function useSignOut(): SignOutState {
  const navigate = useNavigate();
  const { signOut: revokeSession } = useSession();
  const busyRef = useRef(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const signOut = useCallback(async () => {
    if (busyRef.current) return;
    busyRef.current = true;
    setBusy(true);
    setError(null);
    try {
      const outcome = await revokeSession();
      if (outcome === "unconfirmed") {
        // Local private state is already cleared by the session provider. Do not
        // navigate with a success notice: the server revocation is unconfirmed.
        setError(
          "Sign out could not be confirmed, so Melodee cannot say the server ended this session. " +
            "Private content has been cleared from this browser. Retry to complete server sign-out.",
        );
        return;
      }
      navigate(
        outcome === "already_signed_out"
          ? "/auth/login?alreadySignedOut=1"
          : "/auth/login?signedOut=1",
        { replace: true },
      );
    } catch {
      setError(
        "Sign out could not be confirmed. Your session may still be active. Try again.",
      );
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  }, [navigate, revokeSession]);

  return { busy, error, signOut };
}
