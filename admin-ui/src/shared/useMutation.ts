import { useCallback, useRef, useState } from "react";
import { ApiError } from "../api/errors";

const DEFAULT_TIMEOUT_MS = 45_000;
const TIMEOUT_CODE = "outcome_unknown";

/**
 * Mutation state with duplicate-submit prevention and an explicit unknown-outcome
 * timeout. It never retries a mutation and never optimistically reports success.
 * On timeout the caller must re-read the affected resource before reissuing.
 */
export function useMutation<TArgs extends unknown[], TResult>(
  operation: (...args: TArgs) => Promise<TResult>,
  options: { timeoutMs?: number } = {},
) {
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<ApiError | null>(null);
  const [result, setResult] = useState<TResult | null>(null);
  const inFlight = useRef(false);

  const run = useCallback(
    async (...args: TArgs): Promise<TResult | null> => {
      if (inFlight.current) return null;
      inFlight.current = true;
      setPending(true);
      setError(null);
      setResult(null);
      const timeoutMs = options.timeoutMs ?? DEFAULT_TIMEOUT_MS;
      let timer: number | undefined;
      try {
        const timeout = new Promise<never>((_, reject) => {
          timer = window.setTimeout(() => {
            reject(
              new ApiError({
                kind: "network",
                status: 0,
                code: TIMEOUT_CODE,
              }),
            );
          }, timeoutMs);
        });
        const value = await Promise.race([operation(...args), timeout]);
        setResult(value);
        return value;
      } catch (caught) {
        const apiError =
          caught instanceof ApiError
            ? caught
            : new ApiError({
                kind: "contract",
                status: 0,
                code: "unexpected_error",
                cause: caught,
              });
        setError(apiError);
        return null;
      } finally {
        if (timer !== undefined) window.clearTimeout(timer);
        inFlight.current = false;
        setPending(false);
      }
    },
    [operation, options.timeoutMs],
  );

  const reset = useCallback(() => {
    setError(null);
    setResult(null);
  }, []);

  return { run, pending, error, result, reset };
}
