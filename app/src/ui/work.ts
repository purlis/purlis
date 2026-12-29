// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A press at work** (#10789), for every family that is pressed: the button's, the status item's
 * and the card button's. The button family's docs say how it is shown (`ui/button/Button.tsx`).
 */
import { useEffect, useRef, useState } from "react";
import type { ButtonProps as AriaButtonProps, PressEvent } from "react-aria-components";

/** What a pressed control's owner says of its work. */
export interface Work {
  /** **What its press started is still at work**, where its owner knows it. A press whose handler
   *  returns a promise needs none. */
  pending?: boolean;
  /** **Off for now, keeping the focus**: one beside the one at work, or one whose act lacks
   *  something the screen says. */
  unavailable?: boolean;
}

/** What a screen reader hears of a button at work whose words do not say so. */
export const WORKING = "Working…";

/** How long a press is at work before the button shows and says it: a faster one is over first. */
export const SHOWN_AFTER_MS = 150;

/** Whether `working` has lasted long enough to be shown. One drawn already at work shows it at
 *  once, since no press of it is there to flash. */
function useLasting(working: boolean): boolean {
  const [lasted, setLasted] = useState(working);
  useEffect(() => {
    if (!working) return;
    const shown = setTimeout(() => setLasted(true), SHOWN_AFTER_MS);
    return () => {
      clearTimeout(shown);
      setLasted(false);
    };
  }, [working]);
  return working && lasted;
}

/**
 * **A button's work**: its owner's `pending`, or its own while the promise its `onPress` returned
 * is out. A second press before the first is drawn starts nothing. A rejection ends it and goes
 * on to the window, as it did: the button hides no refusal.
 */
export function useWork<Props extends Work & Pick<AriaButtonProps, "onPress">>(given: Props) {
  const { pending = false, unavailable, onPress, ...rest } = given;
  const [own, setOwn] = useState(false);
  const out = useRef(false);
  const press = (event: PressEvent) => {
    if (out.current) return;
    const answer: unknown = onPress?.(event);
    if (!(answer instanceof Promise)) return;
    out.current = true;
    setOwn(true);
    void answer.finally(() => {
      out.current = false;
      setOwn(false);
    });
  };
  const held = pending || own;
  const working = useLasting(held);
  // A button off beside the one at work fades no sooner than that one turns: after a fast press
  // neither has moved.
  const off = useLasting(unavailable === true);
  const quiet = (held || unavailable === true) && !working && !off;
  return {
    working,
    props: {
      ...rest,
      onPress: onPress === undefined ? undefined : press,
      ...(held ? { "aria-busy": true } : {}),
      ...(working ? { isPending: true } : {}),
      // Until it is shown, it takes no press, as an unavailable button takes none, and is drawn as
      // it was.
      ...(quiet ? { "data-held": "" } : {}),
      ...(held || unavailable === true ? { "aria-disabled": true } : {}),
    },
  };
}
