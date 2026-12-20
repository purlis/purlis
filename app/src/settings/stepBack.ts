// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { createContext, useCallback, useContext, useEffect, useRef, type RefObject } from "react";

/**
 * **One step back inside Settings, as Esc asks for it** (#10000, spec #9987 § Keys and focus):
 * the rungs of the Esc ladder that only the level on screen knows of. It leaves the raw editor if
 * a file's text is on screen, else clears the filter if it holds anything, and answers whether it
 * did either; the cover closes Settings only when it did neither (`Cover.tsx`). With the keyboard
 * in an editor that is not the raw one (`inAnotherEditor`), the filter is left alone: that
 * editor's Esc is its own.
 */
export type StepBack = (inAnotherEditor: boolean) => boolean;

/** How the level on screen hands the cover its step back, and takes it away (`undefined`). */
type Hold = (step: StepBack | undefined) => void;

/** The cover's way of being handed the level's step back. */
export const StepBackHeld = createContext<Hold | undefined>(undefined);

/** The cover's half: the level's step back as it was handed over, and the way to hand it over. */
export function useStepBackHolder(): { stepBackRef: RefObject<StepBack | undefined>; hold: Hold } {
  const stepBackRef = useRef<StepBack | undefined>(undefined);
  const hold = useCallback<Hold>((step) => {
    stepBackRef.current = step;
  }, []);
  return { stepBackRef, hold };
}

/** The level's half: offers `step` to the cover for as long as the level is drawn. */
export function useStepBack(step: StepBack): void {
  const hold = useContext(StepBackHeld);
  const latest = useRef(step);
  useEffect(() => {
    latest.current = step;
  });
  useEffect(() => {
    if (hold === undefined) return;
    hold((inAnotherEditor) => latest.current(inAnotherEditor));
    return () => hold(undefined);
  }, [hold]);
}
