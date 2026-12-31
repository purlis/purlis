// PROTOTYPE (#10909), throwaway: never merged. The one way a choice moves (136): the plate goes from what was chosen to what is,
// and what that opens fades in. Only what is painted moves, and only by transform and opacity: the choice itself is made at the
// press, so nothing waits for it. A press on the way goes on from where the plate is; a held key moves it at once.
import { useEffect } from "react";

export const EASE = "cubic-bezier(0.2, 0, 0, 1)", MOVES = 150, FADES = 100;
type Part = "::before" | "::after";
type Kind = {
  /** What holds the choices, the chosen one in it, and what of that one carries the plate in its `::before`. */
  box: string; on: string; host?: string;
  /** Corners that keep their size: they go with an edge of the plate. */
  edges?: [string | null, Part, "left" | "right"][];
  opens?: (on: Element, box: Element) => Iterable<Element>;
};
const CHOSEN = '[data-part="root"]:is([data-selected], [aria-current="true"])';
const lists = (within: string) => document.querySelectorAll(`${within} :is(.w-scroll, .n-asks)`);
const KINDS: Kind[] = [
  // Settings has a list for each group of its pages: the plate goes from one to another.
  { box: ".sf-pages", on: CHOSEN, host: '[role="gridcell"]', opens: () => document.querySelectorAll(".sf-page") },
  { box: ':is([data-scope="tree"], [data-scope="list"])[data-part="body"]:not(.sf-pages *)', on: CHOSEN, host: '[role="gridcell"]' },
  { box: ".w-workspaces", on: ".w-ws[aria-current]:not([data-dashed])", opens: () => lists(".w-side") },
  { box: ".w-parts", on: '.w-seg[aria-pressed="true"]', opens: (_, box) => box.closest(".w-view, .n-view")?.querySelectorAll(":is(.w-scroll, .n-asks)") ?? [] },
  { box: ".w-end", on: '.w-view-icon[data-lit="open"]', opens: (on) => { const id = on.getAttribute("data-view-icon"); return id ? lists(`.w-view[data-view="${id}"]`) : []; } },
  { box: ".sf-levels", on: '[data-scope="segment"][data-selected]', opens: () => document.querySelectorAll(".sf-page, .sf-side .calm-list") },
  { box: '.w-strip [role="tablist"]', on: ".w-tab[data-on]", edges: [[null, "::after", "left"], ['[role="tab"]', "::before", "right"]] },
];
const BOXES = KINDS.map((one) => one.box).join(", ");
type Plate = { left: number; top: number; width: number; height: number };
const held = new Map<Element, { on: Element; at: Plate }>();
const going = new WeakMap<Element, { all: Animation[]; from: Plate; to: Plate; since: number; end: () => void }>();
/** A key that is held down: every step of it stands at once. */
let repeats = false;

const plateOf = (kind: Kind, on: Element): Plate => {
  const host = kind.host ? on.querySelector(kind.host) ?? on : on;
  const look = getComputedStyle(host, "::before");
  const box = (getComputedStyle(host).position === "static" ? on : host).getBoundingClientRect();
  return { left: box.left + (parseFloat(look.left) || 0), top: box.top + (parseFloat(look.top) || 0), width: parseFloat(look.width) || box.width, height: parseFloat(look.height) || box.height };
};
/** Where a plate on its way is now. */
const midway = (on: Element): Plate | undefined => {
  const now = going.get(on);
  if (!now) return undefined;
  const share = now.all[0]?.effect?.getComputedTiming().progress ?? 1;
  const mix = (from: number, to: number) => from + (to - from) * share;
  return { left: mix(now.from.left, now.to.left), top: mix(now.from.top, now.to.top), width: mix(now.from.width, now.to.width), height: mix(now.from.height, now.to.height) };
};
const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches || document.documentElement.dataset.motion === "reduced";

function go(kind: Kind, box: Element, on: Element, from: Plate, to: Plate) {
  const host = kind.host ? on.querySelector(kind.host) ?? on : on;
  const how = { duration: MOVES, easing: EASE };
  const by = `translate(${from.left - to.left}px, ${from.top - to.top}px)`;
  const all = [host.animate([{ transform: by }, { transform: "none" }], { ...how, pseudoElement: "::before" })];
  for (const [css, part] of kind.edges ?? []) {
    const what = css === null ? on : on.querySelector(css);
    const far = from.left - to.left;
    if (what) all.push(what.animate([{ transform: `translateX(${far}px)` }, { transform: "none" }], { ...how, pseudoElement: part }));
  }
  on.setAttribute("data-glides", "");
  box.setAttribute("data-gliding", "");
  const end = () => {
    going.delete(on);
    on.removeAttribute("data-glides");
    for (const one of all) one.cancel();
    if (!box.querySelector("[data-glides]")) box.removeAttribute("data-gliding");
  };
  going.set(on, { all, from, to, since: performance.now(), end });
  all[0].onfinish = end;
}
/** What this change made. An ask that stands in the new list too stays as it is: only what came fades in (159, 14). */
let made = new Set<Element>();
const came = (one: Element): Element[] => { const asks = one.matches(".n-asks") ? [...one.children] : []; return asks.length && !made.has(one) && ![...made].some((two) => two.contains(one)) ? asks.filter((two) => made.has(two)) : [one]; };
export const fade = (some: Iterable<Element>) => { if (!still() && !repeats) for (const one of [...some].flatMap(came)) one.animate([{ opacity: 0.25 }, { opacity: 1 }], { duration: FADES, easing: EASE }); };

function look(box: Element) {
  const kind = KINDS.find((one) => box.matches(one.box));
  const on = kind && box.querySelector(kind.on);
  if (!kind) return;
  if (!on) { held.delete(box); return; }
  const was = held.get(box);
  if (was?.on === on) return;
  const from = was && (midway(was.on) ?? (was.on.isConnected && box.contains(was.on) ? plateOf(kind, was.on) : was.at));
  if (was) going.get(was.on)?.end();
  going.get(on)?.end();
  const at = plateOf(kind, on);
  held.set(box, { on, at });
  if (!was || !from || still()) return;
  const seen = (box.closest(".w-scroll") ?? box).getBoundingClientRect();
  const sees = (one: Plate) => one.top + one.height > seen.top && one.top < seen.bottom && one.width > 0;
  if (!repeats && sees(from) && sees(at) && (Math.abs(from.left - at.left) > 1 || Math.abs(from.top - at.top) > 1)) go(kind, box, on, from, at);
  fade(kind.opens?.(on, box) ?? []);
}

export function useGlide() {
  useEffect(() => {
    const root = document.querySelector(".w-window")!;
    for (const box of root.querySelectorAll(BOXES)) look(box);
    // Told before the next frame is painted, so the plate never stands at its new place first.
    const seen = new MutationObserver((all) => {
      const boxes = new Set<Element>(); made = new Set(all.flatMap((one) => [...one.addedNodes]).filter((one): one is Element => one instanceof Element));
      for (const one of all) {
        const at = one.target as Element, box = at.closest(BOXES);
        if (box) boxes.add(box);
        if (one.type === "childList") for (const made of one.addedNodes) if (made instanceof Element) { if (made.matches(BOXES)) boxes.add(made); made.querySelectorAll(BOXES).forEach((box) => boxes.add(box)); }
      }
      for (const box of held.keys()) if (!box.isConnected) held.delete(box);
      boxes.forEach(look);
    });
    seen.observe(root, { subtree: true, childList: true, attributes: true, attributeFilter: ["aria-current", "aria-pressed", "data-selected", "data-lit", "data-on"] });
    const key = (event: KeyboardEvent) => { repeats = event.repeat; }, press = () => { repeats = false; };
    addEventListener("keydown", key, true); addEventListener("keyup", press, true); addEventListener("pointerdown", press, true);
    return () => { seen.disconnect(); held.clear(); removeEventListener("keydown", key, true); removeEventListener("keyup", press, true); removeEventListener("pointerdown", press, true); };
  }, []);
}
