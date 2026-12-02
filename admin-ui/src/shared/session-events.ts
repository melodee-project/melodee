type Listener = () => void;

const listeners = new Set<Listener>();

/** Subscribe to a confirmed 401 that survived the single cookie refresh. */
export function onSessionExpired(listener: Listener): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function emitSessionExpired(): void {
  for (const listener of [...listeners]) listener();
}
