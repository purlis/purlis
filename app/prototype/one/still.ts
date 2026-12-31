// PROTOTYPE (#10909), throwaway: never merged. Nothing is drawn with a measure of the frame before (159, M2 to M4).
import { flushSync } from "react-dom";

/** Told of a size after the frame's layout and before its paint: what it sets is drawn in that same frame. */
export const sized = (look: () => void) => new ResizeObserver(() => flushSync(look));

/** A button that something else moved takes no press for 300 ms: the hand meant what stood there (159, M1). */
export function movedJustNow(button: HTMLElement | null) {
  if (!button) return false;
  const at = Math.round(button.getBoundingClientRect().left), was = stood.get(button), now = performance.now();
  if (was === undefined || Math.abs(was.at - at) > 1) stood.set(button, { at, since: was === undefined ? -1000 : now });
  return now - stood.get(button)!.since < 300;
}
const stood = new WeakMap<HTMLElement, { at: number; since: number }>();
