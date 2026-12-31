// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **An edge being dragged** (#11106): a split's separator, a side column's or the Panel's. The
 * frames follow the hand on every step, and a terminal keeps the columns it has, cut off at its
 * pane's edge, until the hand has been still for {@link STILL_MS}. Then it is fitted once, so its
 * program is told one new size for a drag and not one a step.
 *
 * **Nothing waits for the drag to end.** A press whose release never reaches the window, or a
 * hand that rests with the button down, still gets its fit: only another step puts it off.
 *
 * What the size changes for any other reason (a pane opened, closed or split, the window's own
 * size, an arrow key on a separator) is fitted at once, as nothing says an edge is held.
 */

/** How long the hand is still before what it resized is fitted, in milliseconds. */
export const STILL_MS = 100;

/** Whether an edge of `page` is held now, as `react-resizable-panels` marks its separator. */
const edgeHeld = (page: Document) => page.querySelector('[data-separator="active"]') !== null;

/** Runs `refit` for each change of one element's size: at once, or once a dragged edge rests. */
export type EdgeFits = {
  /** The element changed size. */
  resized: () => void;
  /** Withdraws a `refit` still waiting, for a pane that goes before the hand rests. */
  forget: () => void;
};

export function fitsOnceTheEdgeRests(page: Document, refit: () => void): EdgeFits {
  let waiting: ReturnType<typeof setTimeout> | undefined;
  // The first size heard is no step of a drag: it is the pane coming up, even under a held edge.
  let seen = false;
  const forget = () => clearTimeout(waiting);
  return {
    resized: () => {
      forget();
      if (seen && edgeHeld(page)) waiting = setTimeout(refit, STILL_MS);
      else refit();
      seen = true;
    },
    forget,
  };
}
