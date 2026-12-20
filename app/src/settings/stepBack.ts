// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { createContext, useContext, useEffect, useRef, type RefObject } from "react";

/**
 * **One step back inside Settings, as Esc asks for it** (#10000, spec #9987 § Keys and focus):
 * the rungs of the Esc ladder that only the level on screen knows of. It leaves the raw editor if
 * a file's text is on screen, else clears the filter if it holds anything, and answers whether it
 * did either; the cover closes Settings only when it did neither (`Cover.tsx`).
 */
export type StepBack = () => boolean;

/** Where the level on screen leaves its step back for the cover to ask. */
export const StepBackHeld = createContext<RefObject<StepBack | undefined> | undefined>(undefined);

/** The cover's half: where the level's step back is held while it is drawn. */
export function useStepBackHolder(): RefObject<StepBack | undefined> {
  return useRef<StepBack | undefined>(undefined);
}

/** The level's half: offers `step` to the cover for as long as the level is drawn. */
export function useStepBack(step: StepBack): void {
  const held = useContext(StepBackHeld);
  const latest = useRef(step);
  useEffect(() => {
    latest.current = step;
  });
  useEffect(() => {
    if (held === undefined) return;
    const own: StepBack = () => latest.current();
    held.current = own;
    return () => {
      if (held.current === own) held.current = undefined;
    };
  }, [held]);
}
