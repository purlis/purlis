// PROTOTYPE (#10907), throwaway: never merged. Where the keyboard was before it went to an ask, and
// the way back; and what keeps a second press from meaning something else: the place that was
// pressed takes no other press for a moment, and an Enter meant for an ask stays out of a terminal.
import { get, say, toTerminal } from "../whole/store";

/** The last press was a key's, so the keyboard goes on to the next ask; else it goes back. */
export let byKey = false;
addEventListener("keydown", () => { byKey = true; document.documentElement.dataset.keys = ""; }, true);

// ---- A quiet word ------------------------------------------------------------------------------
let word: HTMLElement | null = null;
let hush = 0;
/** Said beside what was pressed, over everything and moving nothing: why a press did nothing. */
export function tell(says: string, x: number, y: number) {
  if (!word) { word = document.createElement("p"); word.className = "n-told"; word.setAttribute("role", "status"); document.body.append(word); }
  word.textContent = says;
  word.style.insetInlineStart = `${Math.max(8, Math.min(innerWidth - word.offsetWidth - 8, x - word.offsetWidth / 2))}px`;
  word.style.insetBlockStart = `${y - 34 < 8 ? y + 18 : y - 34}px`;
  clearTimeout(hush);
  hush = window.setTimeout(() => { word!.textContent = ""; }, 2500);
}
const tellAt = (says: string, el: Element) => { const at = el.getBoundingClientRect(); tell(says, at.left + Math.min(at.width / 2, 160), Math.max(at.top, 8)); };

// ---- The place that was pressed ----------------------------------------------------------------
type Zone = { left: number; top: number; right: number; bottom: number };
type At = { x: number; y: number; zone: Zone };
type Held = At & { until: number; says: string };
/** After a first step of two no time frees the place: only the pointer, by leaving it. */
export const STEP = Infinity;
const MOMENT = 1800;
let held: Held[] = [];
let pointer = { x: -99, y: -99 };
let pressed: At | null = null;
const zoneOf = (on: Element, x: number, y: number): Zone => {
  const at = on.closest("button, [role='menuitem'], a")?.getBoundingClientRect();
  const box = at && at.width > 0 ? at : { left: x, top: y, right: x, bottom: y };
  return { left: Math.min(box.left, x), top: Math.min(box.top, y), right: Math.max(box.right, x), bottom: Math.max(box.bottom, y) };
};
const inside = ({ zone }: At, at: { x: number; y: number }) => at.x >= zone.left && at.x <= zone.right && at.y >= zone.top && at.y <= zone.bottom;
/** Whether what this answer says was seen where it stands, and what it says: `one/settled.tsx`. */
let rule: { may: (on: Element) => boolean; words: (on: Element) => string | undefined } = { may: () => true, words: () => undefined };
export const watchPlaces = (says: typeof rule) => { rule = says; };
const settled = (on: Element) => rule.may(on);
const JUST = "Not counted. It came, moved or changed just now. Read it and press again";
/** What was pressed, and what it said then: at the release it has to say the same. */
let down: { on: Element; words: string | undefined } | null = null;
const changed = (on: Element) => (down?.words !== undefined && (!down.on.isConnected || rule.words(down.on) !== down.words)) || !settled(on);
/** Where this press is: a pointer's place, or nothing for a key's. */
export const here = (): At | null => (byKey ? null : pressed);
/** What stands here changed, so the place takes no press until the pointer leaves it, or for a
 *  moment. Every other place answers at once. */
export function hold(at: At | null = here(), says = "Pressed twice, counted once", ms = MOMENT) {
  if (!at || !inside(at, pointer)) return;
  held = [...held.filter((one) => one.x !== at.x || one.y !== at.y), { ...at, says, until: performance.now() + ms }];
}
addEventListener("pointermove", (event) => {
  pointer = { x: event.clientX, y: event.clientY };
  if (held.length) held = held.filter((one) => inside(one, pointer));
}, true);
// A key in between, such as Escape: what is pressed after it is no second half of a double press.
// A first step is another thing: Escape out of the changes leaves the pointer where the yes is.
addEventListener("keydown", () => { held = held.filter((one) => one.until === STEP); }, true);
/** A menu is drawn beside the window, not in it; the prototype's own bar is no part of it. */
const ofTheWindow = (on: Element) => on.closest(".one-bar, .one-list") === null;
let eats = false;
addEventListener("pointerdown", (event) => {
  byKey = false;
  delete document.documentElement.dataset.keys;
  pointer = { x: event.clientX, y: event.clientY };
  const on = event.target as Element;
  pressed = { ...pointer, zone: zoneOf(on, event.clientX, event.clientY) };
  const now = performance.now();
  if (on.closest(".w-answers, .one-often")) fresh = now + 1500;
  const why = settled(on) ? undefined : JUST;
  const one = held.find((two) => inside(two, pointer) && two.until > now) ?? (why && { says: why });
  // On anything else than a button nothing would have come of it, and that is said too.
  eats = one !== undefined && ofTheWindow(on) && on.closest("button, [role='menuitem'], a") !== null;
  if (one && ofTheWindow(on)) tell(one.says, event.clientX, event.clientY);
  down = eats ? null : { on, words: rule.words(on) };
}, true);
addEventListener("pointerup", (event) => {
  const on = event.target;
  if (eats || !down || !(on instanceof Element) || !ofTheWindow(on) || !changed(on)) return;
  // The button lets go of the press, and what follows it (`click`) is eaten below.
  down.on.dispatchEvent(new PointerEvent("pointercancel", { bubbles: true, pointerId: event.pointerId, pointerType: event.pointerType }));
  eats = true;
  tell(JUST, event.clientX, event.clientY);
}, true);
for (const kind of ["pointerdown", "mousedown", "pointerup", "mouseup", "click"] as const) addEventListener(kind, (event) => {
  // A click a key or a script makes has no place.
  if (!eats || (kind === "click" && (event as MouseEvent).detail === 0)) return;
  event.preventDefault();
  event.stopImmediatePropagation();
  if (kind === "click") eats = false;
}, true);
// By key it is the same rule, in the press itself; and for a press an aid makes, which has no pointer and no key.
let keyed = false, keyAt = 0;
addEventListener("keydown", (event) => {
  if (event.key !== "Enter" && event.key !== " ") return;
  keyAt = event.timeStamp;
  const on = event.target as Element;
  keyed = !on.matches("textarea, input") && !settled(on);
  if (!event.repeat) down = keyed ? null : { on, words: rule.words(on) };
  if (!keyed) return;
  event.preventDefault();
  event.stopImmediatePropagation();
  if (!event.repeat) tellAt(JUST, on);
}, true);
addEventListener("keyup", (event) => {
  if (!event.isTrusted || keyed || !down || (event.key !== "Enter" && event.key !== " ") || !changed(event.target as Element)) return;
  event.preventDefault();
  event.stopImmediatePropagation();
  tellAt(JUST, event.target as Element);
  down = null;
  // Let go beside the button: that ends its press and does nothing.
  document.body.dispatchEvent(new KeyboardEvent("keyup", { key: event.key, code: event.code, bubbles: true }));
}, true);
for (const kind of ["keyup", "click"] as const) addEventListener(kind, (event) => {
  const aid = kind === "click" && (event as MouseEvent).detail === 0 && event.timeStamp - keyAt > 500 && !settled(event.target as Element);
  if (!keyed && !aid) return;
  if (kind === "click" && (event as MouseEvent).detail !== 0) return;
  event.preventDefault();
  event.stopImmediatePropagation();
  if (kind === "keyup") keyed = false;
  if (aid) tellAt(JUST, event.target as Element);
}, true);

// ---- Back to where the keyboard was --------------------------------------------------------------
const WORK = ".n-term, .n-settings, .w-tabs, [aria-label='Navigation']";
let last: HTMLElement | null = null;
addEventListener("focusin", (event) => { if ((event.target as Element).closest?.(WORK)) last = event.target as HTMLElement; }, true);

/** The terminal the person typed in last: only there does an answer hand the keyboard back. */
let typedIn: Element | null = null;
addEventListener("keydown", (event) => {
  const on = event.target as Element;
  if (event.key.length === 1 && !event.metaKey && !event.ctrlKey && on.closest?.(".n-term")) typedIn = on;
}, true);
let mine = 0;
addEventListener("keydown", () => { mine += 1; }, true);
addEventListener("pointerdown", () => { mine += 1; }, true);
/** An ask comes into view from its first line, however large the text is. */
function reach(to: HTMLElement) {
  const list = to.closest(".n-asks");
  if (!to.matches("[data-ask], [data-ghost]") || !list) return to.focus({ preventScroll: !byKey });
  to.focus({ preventScroll: true });
  if (byKey) to.scrollIntoView({ block: to.offsetHeight > list.clientHeight - 24 ? "start" : "nearest" });
}
/** Asked for again until it is there or the person presses anything: what just closed may hand the
 *  keyboard back a moment later. */
export function keyTo(find: () => HTMLElement | null | undefined) {
  const now = ++mine;
  const go = () => { if (now === mine) { const to = find(); if (to && document.activeElement !== to) reach(to); } };
  go();
  for (const at of [16, 60, 160]) setTimeout(go, at);
}
/** Until when a bare Enter, as the first key, is an ask's and not the terminal's. */
let fresh = 0;
const FRONT = ".w-pane[data-front] .n-term textarea";
/** `answered`: a press ended an ask, and the keyboard goes back by itself. */
export function goBack(answered = false) {
  // A second hand-back, such as a card that closes after its last answer, does not end it early.
  if (answered) fresh = performance.now() + 1500;
  // They typed in no terminal: then what is typed next is meant for none. The keyboard rests on the list.
  const terminal = last?.isConnected ? last.closest(".n-term") !== null : true;
  if (answered && terminal && !(typedIn?.isConnected && (typedIn === last || !last?.isConnected))) return keyTo(() => document.querySelector<HTMLElement>('[data-view="asks"] .n-asks') ?? document.querySelector<HTMLElement>(".w-pane[data-front]"));
  if (last?.isConnected && last.closest("[inert]") === null) return keyTo(() => (last?.isConnected ? last : null));
  if (last?.isConnected) { const to = last; return keyTo(() => (to.closest("[inert]") ? null : to)); }
  // At once where it can be: what is typed right after an answer is the terminal's.
  if (document.querySelector(FRONT)) return keyTo(() => document.querySelector<HTMLElement>(FRONT));
  toTerminal();
}
let dropping = false;
addEventListener("keydown", (event) => {
  const first = fresh > 0 && event.timeStamp < fresh;
  fresh = 0;
  if (!(event.target as Element).closest?.(".n-term")) {
    dropping = false;
    // However the keyboard comes to a terminal (an answer, a row, ⌘K), a second Enter right after the first is not its.
    if (event.key === "Enter" || (event.key === " " && (event.target as Element).closest?.("[data-ask], .n-ghost, .n-view, .n-asks"))) fresh = event.timeStamp + 1500;
    return;
  }
  const bare = event.key === "Enter" && !event.shiftKey && !event.altKey && !event.metaKey && !event.ctrlKey && !event.isComposing;
  // Held down, it is still that one press.
  dropping = bare && (first || (dropping && event.repeat));
  if (!dropping) return;
  event.preventDefault();
  event.stopImmediatePropagation();
  if (event.repeat) return;
  const says = "That Enter was not typed: it came right after another one";
  if (get().result?.undo) tellAt(says, event.target as Element); else say(says);
}, true);

// ---- Where the keyboard rests ----------------------------------------------------------------
/** An ask's first answer that is no Allow; its row, when it is closed. */
export const firstOf = (on: Element | null | undefined) => on == null ? null : on.matches("button") ? (on as HTMLElement)
  : on.querySelector<HTMLElement>("[data-no], [data-write], .n-reply textarea") ?? on.querySelector<HTMLElement>(".w-answers button:not([data-yes]), button");
/** It rests on an ask itself, or on a word that says how one ended: Enter there answers nothing, and
 *  one Tab goes to the first answer. */
addEventListener("keydown", (event) => {
  const on = event.target as HTMLElement;
  if (event.metaKey || event.ctrlKey || event.altKey || !on.matches?.(".n-ask *, .n-ask, .n-ghost, .n-ghost *, .n-view *, .n-row")) return;
  const rests = on.matches("[data-rest]");
  const over = on.closest(".n-ghost") !== null;
  if (event.key === "Tab" && !event.shiftKey && rests && !over) {
    const to = firstOf(on.closest(".n-ask, .n-view"));
    // While its changes are read its answers are under them: then Tab goes on as it would.
    if (!to || to.closest("[inert]")) return;
    event.preventDefault();
    return to.focus();
  }
  if ((event.key === "Enter" || event.key === " ") && rests) {
    event.preventDefault();
    if (!event.repeat) tellAt(over ? "This one is over. Escape goes back" : "Nothing is chosen. Tab goes to the answers", on);
    return;
  }
  if (event.key.length === 1 && event.key !== " " && !on.matches("textarea, input")) tellAt("The keyboard is in this ask. Escape goes back", on);
}, true);
/** Nobody takes the keyboard out of the terminal but the person: these stay the window's there. */
export const ours = (event: KeyboardEvent) => event.key === "F6" || (/Mac/.test(navigator.platform) ? event.metaKey : event.ctrlKey && event.shiftKey);
/** An Enter that opened a menu of answers does not also choose its first one. */
let before = { enter: false, at: 0 };
addEventListener("keydown", (event) => {
  const enter = event.key === "Enter" || event.key === " ";
  const again = enter && before.enter && event.timeStamp - before.at < 3000;
  const on = event.target as HTMLElement;
  before = { enter, at: event.timeStamp };
  if (!again || !on.closest?.('[role="menu"][aria-label="Other answers"]')) return;
  event.preventDefault();
  event.stopImmediatePropagation();
  tellAt("Not counted. Choose one with the arrows first", on);
}, true);
