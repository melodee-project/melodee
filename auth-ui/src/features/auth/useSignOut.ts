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
