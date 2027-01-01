// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, type RefObject } from "react";

/**
 * **A view hidden and shown again is where it was** (#11109), in the first picture of it. A region
 * put away is hidden and never unmounted (`RegionFrame`), and WebKit may bring its scroller back at
 * the top. Where it was is written down as it scrolls, and put back as it is shown, before the
 * browser paints it. A move to another region is `viewScroll.ts`'s, and a project's `projectShown`'s.
 */
export function usePlaceKept(view: RefObject<HTMLElement | null>): void {
  useEffect(() => {
    const scroller = view.current;
    if (scroller === null || typeof ResizeObserver === "undefined") return;
    const isShown = () => scroller.clientHeight > 0;
    let shown = isShown();
    let place = scroller.scrollTop;
    const scrolled = () => {
      // What a view says of its place as it comes back is not where the person left it.
      if (shown && isShown()) place = scroller.scrollTop;
    };
    const sized = new ResizeObserver(() => {
      const back = !shown && isShown();
      shown = isShown();
      // Somewhere else than the top, or with the focus in it: it was taken there as it was shown.
      if (!back || scroller.scrollTop !== 0 || place === 0) return;
      if (scroller.contains(document.activeElement)) return;
      scroller.scrollTop = place;
      // Heard now, and not in the next frame: a list drawn in part draws its rows by it.
      scroller.dispatchEvent(new Event("scroll"));
    });
    scroller.addEventListener("scroll", scrolled, { passive: true });
    sized.observe(scroller);
    return () => {
      scroller.removeEventListener("scroll", scrolled);
      sized.disconnect();
    };
  }, [view]);
}
