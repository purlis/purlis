// PROTOTYPE (#10909), throwaway. The app's own rule for a yes (app/src/noticeSettle.ts, useSettledPlace), for the
// whole window at once: an answer that lets something run takes no press for 1.5 s after it was drawn or moved,
// wherever in it the press lands, by pointer or by key. Where answers stand is read by the app's own reader.
import { useLayoutEffect, useRef } from "react";
import { SETTLE_MS } from "../../src/noticeSettle";
import { useWayPlaces } from "../../src/wayPlaces";
import { watchPlaces } from "../notices/place";

/** Every answer that lets something run: in the list, a pane's card, the changes, menus and Settings. */
export const GRANTS = [
  ".w-answers button:not([data-no], [data-cancel], [data-write], [data-reads])", ".one-often button",
  '[role="menu"][aria-label="Other answers"] [role="menuitem"]', '[data-variant="grants"]', "[data-discard]", "[data-grants]", '[data-variant="danger"]',
].map((one) => `.w-window ${one}, body > :not(#root) ${one}`).join(", ");

const off = (el: Element) => el.getAttribute("aria-disabled") === "true" || (el as HTMLButtonElement).disabled === true;
export function Settled() {
  const body = useRef<HTMLElement>(document.body);
  /** What was off and can be pressed now came just now, too. */
  const could = useRef(new WeakMap<Element, { off: boolean; at: number }>());
  const ways = (root: HTMLElement) => {
    const all = [...root.querySelectorAll(GRANTS)];
    for (const one of all) {
      const was = could.current.get(one), now = off(one);
      if (!was || was.off !== now) could.current.set(one, { off: now, at: was && !now ? performance.now() : -Infinity });
    }
    return all;
  };
  const { movedAt } = useWayPlaces(body, ways, () => true);
  useLayoutEffect(() => {
    watchPlaces((on) => {
      const way = on.closest(GRANTS);
      if (!way || off(way)) return true;
      const moved = movedAt(way);
      return performance.now() - Math.max(moved, could.current.get(way)?.at ?? -Infinity) >= SETTLE_MS;
    });
  });
  return null;
}
