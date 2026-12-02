import { lazy, type ComponentType } from "react";

/** Route-level code splitting that preserves the named component export. */
export function lazyPage<M extends Record<string, unknown>, K extends keyof M>(
  loader: () => Promise<M>,
  name: K,
) {
  return lazy(async () => {
    const module = await loader();
    return { default: module[name] as ComponentType };
  });
}
