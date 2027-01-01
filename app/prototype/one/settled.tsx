// PROTOTYPE (#10909), throwaway. The one rule for a yes: it belongs to what was SEEN. Its key is the words, the numbers and
// the place, as they stood in sight, unbroken, for 1.5 s, in a window that is in sight. Any of them changes, the window was
// hidden, or it was not in sight: the time starts again. It is asked at the press and at the release, by pointer and by key
// (`notices/place.ts`). For 300 ms after a scroll no yes counts. The place is read by the app's own reader (wayPlaces.ts).
import { useLayoutEffect, useRef } from "react";
import { SETTLE_MS } from "../../src/noticeSettle";
import { useWayPlaces } from "../../src/wayPlaces";
import { inWindow, viewOf } from "../notices/sight";
import { watchPlaces } from "../notices/place";
import { byOwnTurn } from "./turned";

/** Every answer that lets something run, by what its button says of itself: the one part that draws a yes writes `grants`,
 *  `danger` or `data-grants` (an ask's answer, what leaves this Mac), wherever it stands. No place is named, so none is left out. */
/** While chats are stopped no yes counts: it would say that something goes on. No, reading and leaving do (attack 26). */
const STOPPED = "[data-held] :is(.w-answers button, .one-often button, [data-typed]):not([data-no], [data-reads], [data-write], [data-back], [data-dismiss])";
export const GRANTS = [
  ".w-answers button:not([data-no], [data-cancel], [data-write], [data-reads])", ".one-often button",
  '[role="menu"][aria-label="Other answers"] [role="menuitem"]', '[data-variant="grants"]', "[data-discard]", "[data-grants]", "[data-no][data-waits]", '[data-variant="danger"]:not([data-asks])',
].join(", ");
/** A No, and a Dismiss, are answers too (attack 52): they need no reading to the last line, but the same wait as a yes (59.2). What came, changed, moved
 *  or came back into sight less than 1.5 s ago takes no answer at all: the press was meant for what stood there. What stands longer answers at once. */
export const NOS = ".w-answers button:is([data-no], [data-dismiss]):not([data-waits])";
const MOVED = new URLSearchParams(location.search).get("plant") === "soonno" ? 500 : SETTLE_MS;
let stands = new WeakMap<Element, { spot: string; words: string; at: number; changed: boolean }>();
const stood = (way: Element, now: number) => {
  if (!inWindow()) return false;
  const at = way.getBoundingClientRect(), x = at.left + at.width / 2, y = at.top + at.height / 2;
  // Out of sight, or something lies over it: it comes anew.
  if (at.width === 0 || !hits(way, x, y)) { stands.delete(way); return false; }
  const was = stands.get(way), spot = spotOf(way), words = wordsOf(way);
  if (was && was.spot === spot && was.words === words) return now - was.at >= MOVED || byOwnTurn(way, was.at);
  stands.set(way, { spot, words, at: now, changed: was !== undefined && was.words !== words });
  return byOwnTurn(way, now);
};
const SCROLLED = 300;
/** Nobody looked for this long (the timers slept, the machine was asleep): what stood there counts as not seen. */
const APART = 1200;

const off = (el: Element) => el.getAttribute("aria-disabled") === "true" || (el as HTMLButtonElement).disabled === true;
/** What a yes is about: its card, the changes, its menu or dialog, its row of Settings. */
const surfaceOf = (way: Element) => way.closest('[data-ask], .n-view, [role="menu"], [role="dialog"], [role="alertdialog"], .pg-hunk, [data-setting], .wi-step') ?? way.parentElement ?? way;
/** What goes on by itself says nothing new: the time, how far a slow one is, what is not read yet. */
const LIVE = ".n-left, .n-asker-time, .n-far, .n-trouble, .n-stopped, .n-readto";
function wordsOf(way: Element): string {
  const walk = document.createTreeWalker(surfaceOf(way), NodeFilter.SHOW_TEXT);
  let all = `${way.textContent}\u0000`;
  for (let one = walk.nextNode(); one; one = walk.nextNode()) if (!one.parentElement?.closest(LIVE)) all += one.nodeValue;
  return all;
}
const hits = (el: Element, x: number, y: number) => { const at = document.elementFromPoint(x, y); return at !== null && (el.contains(at) || at.contains(el)); };
/** Since when each line of a card is in sight, by its words, so new words are new lines. A line that was in sight for 300 ms is
 *  read, and stays read out of sight as long as its words are the same (150): long enough to be no flick, short enough for
 *  somebody who reads as they scroll. What lies over a line takes that back. */
const lines = new WeakMap<Element, Map<string, number>>();
const READ = -1, UNSEEN = Infinity;
const cuts = new WeakMap<Element, Element[]>();
/** What inside the card cuts this text off: a long name ends in "…", and that much of it is what can be read. */
const cutBy = (el: Element, card: Element) => {
  const had = cuts.get(el);
  if (had) return had;
  const all: Element[] = [];
  for (let at: Element | null = el; at && at !== card; at = at.parentElement) if (getComputedStyle(at).overflow !== "visible") all.push(at);
  cuts.set(el, all);
  return all;
};
const NOT_READ = `${LIVE}, .sr-only, [aria-hidden="true"], .w-answers, [data-read-part], textarea`;
/** What of a card was not in sight yet: which part, how far down, and whether something lies over it. */
type Gap = { part: "first" | "last" | "middle"; top: number; over: boolean };
const gaps = new WeakMap<Element, Gap>();
/** Every line of the card is in sight with nothing over it, or was. */
function readable(card: Element, at: number): boolean {
  const view = viewOf(card), whole = card.getBoundingClientRect();
  let gap: Gap | undefined;
  const had = lines.get(card), now = new Map<string, number>();
  const walk = document.createTreeWalker(card, NodeFilter.SHOW_TEXT), range = document.createRange();
  for (let one = walk.nextNode(); one; one = walk.nextNode()) {
    const el = one.parentElement!;
    if (!one.nodeValue!.trim() || el.closest(NOT_READ) || !el.checkVisibility({ visibilityProperty: true, opacityProperty: true })) continue;
    range.selectNodeContents(one);
    [...range.getClientRects()].forEach((line, nth) => {
      let { left, right } = line;
      const middle = (line.top + line.bottom) / 2;
      for (const box of cutBy(el, card)) { const at = box.getBoundingClientRect(); left = Math.max(left, at.left); right = Math.min(right, at.right); if (middle < at.top || middle > at.bottom) right = left; }
      if (right - left < 6) return;
      let key = `${one.nodeValue}\u0000${nth}`;
      while (now.has(key)) key += "+";
      const was = had?.get(key) ?? UNSEEN;
      const seen = [left + 2, right - 3].every((x) => { const on = document.elementFromPoint(x, middle); return on !== null && card.contains(on); });
      const away = middle < view.top || middle > view.bottom;
      const is = seen ? (was === READ || at - was >= 300 ? READ : was === UNSEEN ? at : was) : away && was === READ ? READ : UNSEEN;
      now.set(key, is);
      if (is === UNSEEN) gap ??= { part: line.top - whole.top < whole.height / 3 ? "first" : line.top - whole.top > whole.height * 0.6 ? "last" : "middle", top: line.top - whole.top, over: !away };
    });
  }
  lines.set(card, now);
  if (gap) gaps.set(card, gap); else gaps.delete(card);
  return gap === undefined;
}
/** The whole of it, with nothing over it, and all the words it answers. */
function inSight(way: Element, now: number): boolean {
  if (!inWindow()) return false;
  const card = way.closest("[data-ask]"), read = card === null || readable(card, now);
  const at = way.getBoundingClientRect();
  if (!read || at.width === 0 || ![[at.left + 3, at.top + at.height / 2], [at.right - 3, at.top + at.height / 2], [at.left + at.width / 2, at.top + 3], [at.left + at.width / 2, at.bottom - 3]].every(([x, y]) => hits(way, x, y))) return false;
  return true;
}

/** An answer the person types: what they write, and the card growing for it, start nothing again. It waits only for its question, which
 *  has to have stood there unchanged (178). */
let asked = new WeakMap<Element, { q: string; since: number }>();
function typed(way: Element, now: number): boolean {
  const card = way.closest("[data-ask], .n-view");
  if (!card) return false;
  const q = card.querySelector("h2, h3")?.textContent ?? "", was = asked.get(card);
  if (was?.q === q) return now - was.since >= SETTLE_MS;
  asked.set(card, { q, since: now });
  return false;
}
const writes = (way: Element) => way.hasAttribute("data-typed") && way.closest("form")?.contains(document.activeElement) === true;
type Seen = { words: string; since: number; /** When it was first looked at. */ born: number; /** Its words were others before. */ changed?: boolean; /** Where it stands in what holds it, and since when. */ spot: string; stood: number };
const spotOf = (way: Element) => { const box = way.closest(".n-asks, .w-view, .w-pane, [role='dialog'], .wi-main") ?? document.body, a = way.getBoundingClientRect(), b = box.getBoundingClientRect(); return `${Math.round(a.left - b.left)},${Math.round(a.top - b.top + box.scrollTop)}`; };
const AGAIN = "Press again", TOO_SOON = `Too soon. ${AGAIN}`;
export function Settled() {
  const body = useRef<HTMLElement>(document.body);
  /** What was off and can be pressed now came just now, too. */
  const could = useRef(new WeakMap<Element, { off: boolean; at: number }>());
  const near = (one: Element) => { const card = one.closest("[data-ask]")?.getBoundingClientRect(); return !card || (card.bottom > 0 && card.top < innerHeight); };
  const ways = (root: HTMLElement) => {
    const all = [...root.querySelectorAll(GRANTS)].filter(near);
    for (const one of all) {
      const was = could.current.get(one), now = off(one);
      if (!was || was.off !== now) could.current.set(one, { off: now, /* An answer the person types makes its own Send. */ at: was && !now && !one.hasAttribute("data-typed") ? performance.now() : -Infinity });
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
      const since = !inSight(way, now) ? Infinity : was === undefined || was.words !== words || was.since === Infinity ? now : was.since;
      const spot = spotOf(way);
      const is = { words, since, spot, stood: was === undefined ? -Infinity : was.spot === spot ? was.stood : now, born: was?.born ?? now, changed: was !== undefined && (was.words !== words || (was.changed === true && was.since === since)) };
      seen.set(way, is);
      return is;
    };
    /** `drawn`: how it looks. A list that scrolls takes no press for a moment, as another answer may have come under the pointer; but what
     *  stayed in sight begins nothing anew, so it looks as it did (attack 27). */
    const counts = (way: Element, now: number, drawn = false) => {
      const own = typed(way, now);
      if (writes(way)) return own;
      const { since, stood } = see(way, now);
      const from = Math.max(since, drawn ? stood : moved.current(way), could.current.get(way)?.at ?? -Infinity);
      return (now - from >= SETTLE_MS || (since !== Infinity && byOwnTurn(way, from))) && (drawn || !scrolled.some((one) => now - one.at < SCROLLED && one.box.contains(way)));
    };
    const look = () => {
      const now = performance.now();
      if (now - looked > APART || !inWindow()) { seen = new WeakMap(); asked = new WeakMap(); stands = new WeakMap(); }
      looked = now;
      if (!inWindow()) return;
      scrolled = scrolled.filter((one) => now - one.at < SCROLLED);
      // It is drawn quieter while it does not count, and comes up as it starts to.
      // One that is off is looked at too: what is read while it is off is read.
      for (const no of document.querySelectorAll(NOS)) no.toggleAttribute("data-early", near(no) && !stood(no, now) && !off(no));
      for (const way of ways(document.body)) { const is = counts(way, now, true); way.toggleAttribute("data-early", !off(way) && !is); }
    };
    let frame = 0;
    const soon = () => { frame ||= requestAnimationFrame(() => { frame = 0; look(); }); };
    const timer = setInterval(look, 100);
    const words = new MutationObserver((all) => { if (all.some((one) => !(one.target instanceof Element ? one.target : one.target.parentElement)?.closest(".n-term"))) soon(); });
    words.observe(document.body, { childList: true, characterData: true, subtree: true });
    const scroll = (event: Event) => { scrolled = [...scrolled.filter((one) => one.box !== event.target), { at: performance.now(), box: event.target as Node }]; };
    const shown = () => { seen = new WeakMap(); stands = new WeakMap(); asked = new WeakMap(); look(); };
    // From the turn of the wheel on: what it scrolls comes a frame later.
    const wheel = (event: Event) => { for (let at = event.target as Element | null; at; at = at.parentElement) if (at.scrollHeight > at.clientHeight + 1) scrolled = [...scrolled, { at: performance.now(), box: at }]; };
    addEventListener("wheel", wheel, { capture: true, passive: true });
    addEventListener("scroll", scroll, true);
    document.addEventListener("visibilitychange", shown);
    watchPlaces({
      may: (on) => {
        if (on.closest(STOPPED)) return false;
        const no = on.closest(NOS);
        if (no && !off(no)) { const now = performance.now(); if (now - looked > APART) stands = new WeakMap(); return stood(no, now) && !scrolled.some((one) => now - one.at < SCROLLED && one.box.contains(no)); }
        const way = on.closest(GRANTS);
        if (!way || off(way)) return true;
        const now = performance.now();
        if (now - looked > APART) { seen = new WeakMap(); stands = new WeakMap(); }
        return counts(way, now);
      },
why: (on) => {
        if (on.closest(STOPPED)) return { says: "Chats are stopped. Let them start first" };
        const way = on.closest(GRANTS), card = way?.closest<HTMLElement>("[data-ask]"), now = performance.now();
        if (!way) { const no = on.closest(NOS); return { says: no && stands.get(no)?.changed ? `Not counted. Its words changed. ${AGAIN}` : TOO_SOON }; }
        const gap = card ? gaps.get(card) : undefined;
        if (card && gap?.over) return { says: `Not counted. Something lies over ${gap.part === "middle" ? "some of its lines" : `its ${gap.part} lines`}` };
        if (card && gap && now - (seen.get(way)?.born ?? 0) < SETTLE_MS) return { says: `Not counted. Too soon. ${AGAIN}` };
        if (card && gap) return { says: `Not counted. ${gap.part === "middle" ? "Some" : gap.part === "first" ? "First" : "Last"} lines not seen.`, go: () => {
          const list = card.closest<HTMLElement>(".n-asks");
          if (list && card.offsetHeight > list.clientHeight - 8) list.scrollBy({ top: card.getBoundingClientRect().top + gap.top - list.getBoundingClientRect().top - 24 });
          else card.scrollIntoView({ block: "nearest" });
        } };
        if (scrolled.some((one) => now - one.at < SCROLLED && one.box.contains(way))) return { says: `Not counted. It was scrolling. ${AGAIN}` };
        if (writes(way)) return { says: `Not counted. The question came just now. ${AGAIN}` };
        const at = moved.current(way), box = way.getBoundingClientRect();
        if (!hits(way, box.left + box.width / 2, box.top + box.height / 2)) return { says: "Not counted. The button is out of sight", go: () => way.scrollIntoView({ block: "center" }) };
        if (now - at < SETTLE_MS && at - (seen.get(way)?.born ?? at) > 200) return { says: `Not counted. It moved. ${AGAIN}` };
        // It was there, below the edge or under something, and nobody could read it: it did not come (attack 34).
        const is = seen.get(way);
        if (is && !is.changed && is.since !== Infinity && is.since - is.born > 200) return { says: `Not counted. It was not in view yet. ${AGAIN}` };
        return { says: is?.changed ? `Not counted. Its words changed. ${AGAIN}` : TOO_SOON };
      },
      sends: (field) => { const way = (field.closest("form") ?? field.closest("[data-ask], .n-view"))?.querySelector(GRANTS); return way && way.closest("[data-ask], .n-view") ? way : null; },
      words: (on) => { const way = on.closest(GRANTS); return way === null || off(way) ? undefined : wordsOf(way); },
    });
    return () => { clearInterval(timer); cancelAnimationFrame(frame); words.disconnect(); removeEventListener("scroll", scroll, true); removeEventListener("wheel", wheel, true); document.removeEventListener("visibilitychange", shown); };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return null;
}
