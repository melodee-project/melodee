import { useCallback, useEffect, useRef, useState } from "react";
import { ApiError, isAborted } from "../../api/errors";
import { validateMql } from "../../api/endpoints";
import type { MqlValidation } from "../../api/types";
import { MQL_MAX_LENGTH, unicodeLength } from "./dynamicPlaylist";

const DEBOUNCE_MS = 400;

/**
 * Debounced server MQL validation with stale-response protection.
 *
 * The last valid query string is retained rather than a Boolean, so an edited
 * predicate can never save on an earlier validation result. Validation never
 * creates, updates or activates a definition and never starts an evaluation.
 */
export function usePlaylistValidation(query: string) {
  const [validation, setValidation] = useState<MqlValidation | null>(null);
  const [validating, setValidating] = useState(false);
  const [error, setError] = useState<ApiError | null>(null);
  const [validatedQuery, setValidatedQuery] = useState<string | null>(null);
  const sequence = useRef(0);
  const controller = useRef<AbortController | null>(null);
  const mounted = useRef(true);

  const trimmed = query.trim();
  const eligible = trimmed.length > 0 && unicodeLength(trimmed) <= MQL_MAX_LENGTH;
  const [previousTrimmed, setPreviousTrimmed] = useState(trimmed);

  if (previousTrimmed !== trimmed) {
    setPreviousTrimmed(trimmed);
    setValidation(null);
    setValidatedQuery(null);
    setError(null);
    if (!eligible) setValidating(false);
  }

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      sequence.current += 1;
      controller.current?.abort();
    };
  }, []);

  useEffect(() => {
    sequence.current += 1;
    controller.current?.abort();
    if (!eligible) return;
    const seq = sequence.current;
    const timer = window.setTimeout(() => {
      const pending = new AbortController();
      controller.current?.abort();
      controller.current = pending;
      setValidating(true);
      void validateMql(trimmed, pending.signal)
        .then((value) => {
          if (!mounted.current || pending.signal.aborted || seq !== sequence.current)
            return;
          setValidation(value);
          setValidatedQuery(value.valid ? trimmed : null);
          setError(null);
          setValidating(false);
        })
        .catch((caught) => {
          if (!mounted.current || pending.signal.aborted || seq !== sequence.current)
            return;
          if (isAborted(caught)) return;
          setError(
            caught instanceof ApiError
              ? caught
              : new ApiError({
                  kind: "contract",
                  status: 0,
                  code: "unexpected_error",
                  cause: caught,
                }),
          );
          setValidation(null);
          setValidatedQuery(null);
          setValidating(false);
        });
    }, DEBOUNCE_MS);
    return () => {
      window.clearTimeout(timer);
      controller.current?.abort();
    };
    // `eligible` is derived from the trimmed query.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [trimmed]);

  /** Explicit Validate/Save: runs immediately and resolves the current result. */
  const validateNow = useCallback(async (): Promise<MqlValidation | null> => {
    if (!eligible) return null;
    sequence.current += 1;
    const seq = sequence.current;
    controller.current?.abort();
    const pending = new AbortController();
    controller.current = pending;
    setValidating(true);
    setError(null);
    try {
      const value = await validateMql(trimmed, pending.signal);
      if (!mounted.current || seq !== sequence.current) return null;
      setValidation(value);
      setValidatedQuery(value.valid ? trimmed : null);
      setValidating(false);
      return value;
    } catch (caught) {
      if (!mounted.current || seq !== sequence.current) return null;
      if (!isAborted(caught)) {
        setError(
          caught instanceof ApiError
            ? caught
            : new ApiError({
                kind: "contract",
                status: 0,
                code: "unexpected_error",
                cause: caught,
              }),
        );
        setValidation(null);
        setValidatedQuery(null);
      }
      setValidating(false);
      return null;
    }
  }, [eligible, trimmed]);

  return {
    validation,
    validating,
    error,
    validatedQuery,
    /** True when the current trimmed source has a successful server result. */
    currentIsValid: validatedQuery !== null && validatedQuery === trimmed,
    validateNow,
  };
}
