// PROTOTYPE (#10909), throwaway. The one rule for a yes: it belongs to what was SEEN. Its key is the words, the numbers and
// the place, as they stood in sight, unbroken, for 1.5 s, in a window that is in sight. Any of them changes, the window was
// hidden, or it was not in sight: the time starts again. It is asked at the press and at the release, by pointer and by key
// (`notices/place.ts`). For 300 ms after a scroll no yes counts. The place is read by the app's own reader (wayPlaces.ts).
import { useLayoutEffect, useRef } from "react";
import { SETTLE_MS } from "../../src/noticeSettle";
import { useWayPlaces } from "../../src/wayPlaces";
import { inWindow } from "../notices/sight";
import { watchPlaces } from "../notices/place";

/** Every answer that lets something run: in the list, a pane's card, the changes, menus and Settings. */
export const GRANTS = [
  ".w-answers button:not([data-no], [data-cancel], [data-write], [data-reads])", ".one-often button",
  '[role="menu"][aria-label="Other answers"] [role="menuitem"]', '[data-variant="grants"]', "[data-discard]", "[data-grants]", '[data-variant="danger"]',
].map((one) => `.w-window ${one}, body > :not(#root) ${one}`).join(", ");
const SCROLLED = 300;
/** Nobody looked for this long (the timers slept, the machine was asleep): what stood there counts as not seen. */
const APART = 1200;

const off = (el: Element) => el.getAttribute("aria-disabled") === "true" || (el as HTMLButtonElement).disabled === true;
/** What a yes is about: its card, the changes, its menu or dialog, its row of Settings. */
const surfaceOf = (way: Element) => way.closest('[data-ask], .n-view, [role="menu"], [role="dialog"], [role="alertdialog"], .pg-hunk, [data-setting]') ?? way.parentElement ?? way;
/** What goes on by itself says nothing new: the time, how far a slow one is. */
const LIVE = ".n-left, .n-asker-time, .n-far, .n-trouble, .n-stopped";
function wordsOf(way: Element): string {
  const walk = document.createTreeWalker(surfaceOf(way), NodeFilter.SHOW_TEXT);
  let all = `${way.textContent}\u0000`;
  for (let one = walk.nextNode(); one; one = walk.nextNode()) if (!one.parentElement?.closest(LIVE)) all += one.nodeValue;
  return all;
}
const hits = (el: Element, x: number, y: number) => { const at = document.elementFromPoint(x, y); return at !== null && (el.contains(at) || at.contains(el)); };
/** The whole of it, with nothing over it, and its question with it where both have room. */
function inSight(way: Element): boolean {
  if (!inWindow()) return false;
  const at = way.getBoundingClientRect();
  if (at.width === 0 || ![[at.left + 3, at.top + at.height / 2], [at.right - 3, at.top + at.height / 2], [at.left + at.width / 2, at.top + 3], [at.left + at.width / 2, at.bottom - 3]].every(([x, y]) => hits(way, x, y))) return false;
  const card = way.closest(".n-asks [data-ask]");
  const list = card?.closest(".n-asks"), says = card?.querySelector("h3");
  if (!card || !list || !says || card.clientHeight > list.clientHeight) return true;
  const its = says.getBoundingClientRect();
  return hits(card, its.left + 4, its.top + 6);
}

type Seen = { words: string; since: number };
export function Settled() {
  const body = useRef<HTMLElement>(document.body);
  /** What was off and can be pressed now came just now, too. */
  const could = useRef(new WeakMap<Element, { off: boolean; at: number }>());
  const near = (one: Element) => { const card = one.closest("[data-ask]")?.getBoundingClientRect(); return !card || (card.bottom > 0 && card.top < innerHeight); };
  const ways = (root: HTMLElement) => {
    const all = [...root.querySelectorAll(GRANTS)].filter(near);
    for (const one of all) {
      const was = could.current.get(one), now = off(one);
      if (!was || was.off !== now) could.current.set(one, { off: now, at: was && !now ? performance.now() : -Infinity });
    }
    return all;
  };
  const { movedAt } = useWayPlaces(body, ways, () => true);
  const moved = useRef(movedAt);
  moved.current = movedAt;
  useLayoutEffect(() => {
    let seen = new WeakMap<Element, Seen>();
    let looked = performance.now();
    let scrolled: { at: number; box: Node }[] = [];
    const see = (way: Element, now: number): Seen => {
      const words = wordsOf(way), was = seen.get(way);
      const since = !inSight(way) ? Infinity : was === undefined || was.words !== words || was.since === Infinity ? now : was.since;
      const is = { words, since };
      seen.set(way, is);
      return is;
    };
    const counts = (way: Element, now: number) => {
      const { since } = see(way, now);
      return now - Math.max(since, moved.current(way), could.current.get(way)?.at ?? -Infinity) >= SETTLE_MS && !scrolled.some((one) => now - one.at < SCROLLED && one.box.contains(way));
    };
    const look = () => {
      const now = performance.now();
      if (now - looked > APART || !inWindow()) seen = new WeakMap();
      looked = now;
      if (!inWindow()) return;
      scrolled = scrolled.filter((one) => now - one.at < SCROLLED);
      // It is drawn quieter while it does not count, and comes up as it starts to.
      for (const way of ways(document.body)) way.toggleAttribute("data-early", !off(way) && !counts(way, now));
    };
    let asked = 0;
    const soon = () => { asked ||= requestAnimationFrame(() => { asked = 0; look(); }); };
    const timer = setInterval(look, 100);
    const words = new MutationObserver((all) => { if (all.some((one) => !(one.target instanceof Element ? one.target : one.target.parentElement)?.closest(".n-term"))) soon(); });
    words.observe(document.body, { childList: true, characterData: true, subtree: true });
    const scroll = (event: Event) => { scrolled = [...scrolled.filter((one) => one.box !== event.target), { at: performance.now(), box: event.target as Node }]; };
    const shown = () => { seen = new WeakMap(); look(); };
    // From the turn of the wheel on: what it scrolls comes a frame later.
    const wheel = (event: Event) => { for (let at = event.target as Element | null; at; at = at.parentElement) if (at.scrollHeight > at.clientHeight + 1) scrolled = [...scrolled, { at: performance.now(), box: at }]; };
    addEventListener("wheel", wheel, { capture: true, passive: true });
    addEventListener("scroll", scroll, true);
    document.addEventListener("visibilitychange", shown);
    watchPlaces({
      may: (on) => {
        const way = on.closest(GRANTS);
        if (!way || off(way)) return true;
        const now = performance.now();
        if (now - looked > APART) seen = new WeakMap();
        return counts(way, now);
      },
      words: (on) => { const way = on.closest(GRANTS); return way === null || off(way) ? undefined : wordsOf(way); },
    });
    return () => { clearInterval(timer); cancelAnimationFrame(asked); words.disconnect(); removeEventListener("scroll", scroll, true); removeEventListener("wheel", wheel, true); document.removeEventListener("visibilitychange", shown); };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return null;
}
