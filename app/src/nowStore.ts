// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What the window holds outside React and tells its readers at once** (#11108): for what moves
 * rarely and must be shown the moment it is known, such as what waits on the person. What a busy
 * chat does arrives dozens of times a second and is told once a frame instead (`heldStore.ts`).
 */
export type NowStore<T> = {
  subscribe: (listener: () => void) => () => void;
  held: () => T;
};

/** A store that is told things: each change is told to every reader before `change` answers. */
export type HeldNow<T> = NowStore<T> & { change: (how: (was: T) => T) => void };

export function nowStore<T>(first: T): HeldNow<T> {
  let held = first;
  const listeners = new Set<() => void>();
  return {
    subscribe: (listener) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    held: () => held,
    change: (how) => {
      const next = how(held);
      if (next === held) return;
      held = next;
      for (const listener of [...listeners]) {
        try {
          listener();
        } catch (error) {
          // Reported, and the rest are still told.
          queueMicrotask(() => {
            throw error;
          });
        }
      }
    },
  };
}
