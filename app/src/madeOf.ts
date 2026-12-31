// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useLayoutEffect, useMemo, useReducer } from "react";

/**
 * **A size read off the page, held outside React's state** (#11106). A dragged edge changes it at
 * each pixel, and what is drawn from it changes at a few of them: which panes fold, or which tabs
 * fit. So nothing is drawn for the size itself, only for what is made of it ({@link useMadeOf}).
 */
export type Measured<T> = {
  /** What was measured last. */
  now: () => T;
  /** Says what is measured now. */
  is: (next: T) => void;
  /** Hears each measurement, until what it gives back is called. */
  heard: (hears: () => void) => () => void;
};

export function measuredFrom<T>(first: T): Measured<T> {
  let now = first;
  const hearing = new Set<() => void>();
  return {
    now: () => now,
    is: (next) => {
      now = next;
      for (const hears of [...hearing]) hears();
    },
    heard: (hears) => {
      hearing.add(hears);
      return () => void hearing.delete(hears);
    },
  };
}

/**
 * **What `make` makes of a measurement**, drawn again at once when that changes by `same`, and not
 * for a measurement that makes the same. `make` and `same` are kept by the caller from one drawing
 * to the next.
 *
 * A layout effect, not `useSyncExternalStore`: that one listens only after the first paint, and an
 * element measured as it is put up would be painted once as if it had no size.
 */
export function useMadeOf<T, M>(
  measured: Measured<T>,
  make: (size: T) => M,
  same: (one: M, other: M) => boolean,
): M {
  const [changes, drawAgain] = useReducer((count: number) => count + 1, 0);
  const made = useMemo(() => {
    // Named only to be made afresh by it: it counts when the measurement came to make another.
    void changes;
    return make(measured.now());
  }, [make, measured, changes]);
  useLayoutEffect(() => {
    const look = () => {
      if (!same(make(measured.now()), made)) drawAgain();
    };
    // What was measured between the drawing and here, as an element just put up is.
    look();
    return measured.heard(look);
  }, [made, make, measured, same]);
  return made;
}
