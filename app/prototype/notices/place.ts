// PROTOTYPE (#10907), throwaway: never merged. Where the keyboard was before it went to an ask, and
// the way back; and what keeps a second press from meaning something else: the place that was
// pressed takes no other press for a moment, and an Enter meant for an ask stays out of a terminal.
import { SIGHT, TWICE } from "../one/times";
import { get, say, toTerminal } from "../whole/store";

/** The last press was a key's, so the keyboard goes on to the next ask; else it goes back. */
export let byKey = false;
addEventListener("keydown", () => { byKey = true; document.documentElement.dataset.keys = ""; }, true);

// ---- A quiet word ------------------------------------------------------------------------------
let word: HTMLElement | null = null;
let hush = 0;
/** What is read before an answer in it: the note never lies on one of these (143). */
const READ = '[data-ask], .n-view, [role="dialog"], [role="alertdialog"], [role="menu"], .wi-step, [data-setting], .pg-hunk';
/** The line a refusal stood in has its own words again. */
const silent = () => { for (const one of document.querySelectorAll("[data-told]")) one.removeAttribute("data-told"); };
/** Said beside what was pressed, over everything and moving nothing: why a press did nothing. */
export function tell(says: string, x: number, y: number, on?: Element, go?: () => void) {
  if (!word) { word = document.createElement("p"); word.className = "n-told"; word.setAttribute("role", "status"); document.body.append(word); }
  const text = document.createElement("span");
  text.textContent = says;
  word.replaceChildren(text);
  if (go) {
    const show = document.createElement("button");
    show.type = "button"; show.tabIndex = -1; show.textContent = "Show them";
    show.addEventListener("click", () => { word!.textContent = ""; silent(); go(); });
    word.append(" ", show);
  }
  // In a card it takes the place of the asker's line for as long as it is said (182): nothing moves, and no room is kept for it.
  const row = on?.closest(".n-ask")?.querySelector(".w-answers")?.getBoundingClientRect(), card = on?.closest(".n-ask")?.getBoundingClientRect();
  word.toggleAttribute("data-inside", row !== undefined && card !== undefined);
  if (row && card) {
    word.removeAttribute("data-beside");
    // Where the list cuts the card off, the line stands in the list's own foot, which is silent meanwhile: never over its words (178).
    const list = on!.closest(".n-asks"), foot = list?.parentElement?.querySelector<HTMLElement>(".n-below"), strip = foot?.getBoundingClientRect();
    const line = on!.closest(".n-ask")!.querySelector<HTMLElement>(".n-asker") ?? on!.closest(".n-ask")!.querySelector<HTMLElement>("h3");
    const seen = list?.getBoundingClientRect(), own = line?.getBoundingClientRect();
    const cut = seen && own && (own.bottom > seen.bottom || own.top < seen.top);
    const low = (cut || !own) && strip && strip.height >= 16 ? strip : undefined;
    silent();
    if (low) foot!.dataset.told = "";
    else if (line) line.dataset.told = "";
    const wide = line?.matches("h3") ? card.right - own!.left - 44 : card.right - (own?.left ?? 0) - 12;
    Object.assign(word.style, low
      ? { insetInlineStart: `${low.left + 12}px`, insetBlockStart: `${low.top + (low.height - 16) / 2}px`, inlineSize: `${low.width - 24}px` }
      : { insetInlineStart: `${(own ?? row).left}px`, insetBlockStart: `${own ? own.top + (Math.min(own.height, 20) - 16) / 2 : row.bottom + 4}px`, inlineSize: `${wide}px` });
    // The reason is always whole: that it did not count is then only said to the ear.
    if (text.scrollWidth > text.clientWidth && says.startsWith("Not counted. ")) {
      const first = document.createElement("span");
      first.className = "sr-only"; first.textContent = "Not counted. ";
      text.replaceChildren(first, says.slice(13));
    }
    clearTimeout(hush);
    hush = window.setTimeout(() => { word!.textContent = ""; silent(); }, go ? 6000 : 2500);
    return;
  }
  silent();
  // In a menu it stands in that menu, in place of the pressed row's second line (59.8).
  const second = on?.closest('[role="menuitem"]')?.querySelector<HTMLElement>(".n-way > small");
  if (second) {
    const at = second.getBoundingClientRect(), menu = second.closest('[role="menu"]')!.getBoundingClientRect();
    second.dataset.told = "";
    word.removeAttribute("data-beside"); word.toggleAttribute("data-inside", true);
    Object.assign(word.style, { insetInlineStart: `${at.left}px`, insetBlockStart: `${at.top}px`, inlineSize: `${menu.right - at.left - 8}px` });
    clearTimeout(hush);
    hush = window.setTimeout(() => { word!.textContent = ""; silent(); }, 2500);
    return;
  }
  word.style.inlineSize = "";
  const about = on?.closest(READ)?.getBoundingClientRect();
  word.toggleAttribute("data-beside", about !== undefined);
  const { offsetWidth: w, offsetHeight: h } = word;
  let at = [Math.max(8, Math.min(innerWidth - w - 8, x - w / 2)), y - 34 < 8 ? y + 18 : y - 34];
  if (about) {
    const level = Math.max(8, Math.min(innerHeight - h - 8, y - h / 2)), start = Math.max(8, Math.min(innerWidth - w - 8, about.left));
    const free = ([left, top]: number[]) => left >= 8 && top >= 8 && left + w <= innerWidth - 8 && top + h <= innerHeight - 8
      && [0, 0.5, 1].every((a) => [0, 0.5, 1].every((b) => !document.elementFromPoint(left + a * w, top + b * h)?.closest(READ)));
    at = [[about.left - w - 8, level], [about.right + 8, level], [start, about.bottom + 8], [start, about.top - h - 8]].find(free) ?? [(innerWidth - w) / 2, innerHeight - h - 8];
  }
  // On a page of the way in and at a dialog's foot it stands at the button that was pressed, never across the page (177 S1).
  const button = on?.closest(".wi-step footer button, [role=\"dialog\"] footer button, [role=\"alertdialog\"] footer button, [data-setting] button")?.getBoundingClientRect();
  if (button) {
    word.removeAttribute("data-beside");
    const { offsetWidth: w, offsetHeight: h } = word;
    const foot = on!.closest("footer")?.getBoundingClientRect() ?? button, low = on!.closest(".r2-pair")?.getBoundingClientRect().bottom ?? button.bottom, start = Math.max(8, Math.min(innerWidth - w - 8, on!.closest("[data-setting]") ? button.left : button.right - w));
    at = low + 4 + h <= innerHeight - 4 ? [start, low + 4] : [start, foot.top - h - 4];
  }
  word.style.insetInlineStart = `${at[0]}px`;
  word.style.insetBlockStart = `${at[1]}px`;
  clearTimeout(hush);
  hush = window.setTimeout(() => { word!.textContent = ""; }, go ? 6000 : 2500);
}
type Why = { says: string; go?: () => void };
export const tellAt = (is: string | Why, el: Element) => {
  const at = el.getBoundingClientRect(), { says, go } = typeof is === "string" ? { says: is, go: undefined } : is;
  tell(says, at.left + Math.min(at.width / 2, 160), Math.max(at.top, 8), el, go);
  // By key nobody can press the note: what is missing comes into sight by itself.
  if (byKey) go?.();
};

// ---- The place that was pressed ----------------------------------------------------------------
type Zone = { left: number; top: number; right: number; bottom: number };
type At = { x: number; y: number; zone: Zone };
type Held = At & { until: number; says: string };
/** After a first step of two no time frees the place: only the pointer, by leaving it. */
export const STEP = Infinity;
const MOMENT = TWICE;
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
let rule: { may: (on: Element) => boolean; words: (on: Element) => string | undefined; /** Why it does not count. */ why: (on: Element) => Why; /** The yes a Return in this field presses. */ sends: (field: Element) => Element | null } = { may: () => true, words: () => undefined, why: () => ({ says: JUST }), sends: () => null };
export const watchPlaces = (says: typeof rule) => { rule = says; };
const settled = (on: Element) => rule.may(on);
export const JUST = "Not counted. It came, moved or changed just now. Read it and press again";
/** What was pressed, and what it said then: at the release it has to say the same. */
let down: { on: Element; words: string | undefined; /** The button of a pointer's press, and its words then. */ button?: Element; label?: string } | null = null;
/** What a button says; a number in it may go on counting. */
const labelOf = (button: Element) => `${button.getAttribute("aria-label") ?? ""}|${button.textContent}`.replace(/\d+/g, "#");
/** The press began on other words (attack 50): a field that closed under it turned "Read, next" into "Send". It does neither. */
const turned = () => down?.button !== undefined && down.button.isConnected && labelOf(down.button) !== down.label && !TURNS;
const TURNS = new URLSearchParams(location.search).get("plant") === "turning";
const changed = (on: Element) => turned() || (down?.words !== undefined && (!down.on.isConnected || rule.words(down.on) !== down.words)) || !settled(on);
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
  if (on.closest(".w-answers, .one-often")) fresh = now + SIGHT;
  const why = settled(on) ? undefined : rule.why(on);
  const one = held.find((two) => inside(two, pointer) && two.until > now) ?? why;
  // On anything else than a button nothing would have come of it, and that is said too.
  eats = one !== undefined && ofTheWindow(on) && on.closest("button, [role='menuitem'], a") !== null;
  if (one && ofTheWindow(on)) tell(one.says, event.clientX, event.clientY, on, "go" in one ? one.go : undefined);
  const button = on.closest("button");
  down = eats ? null : { on, words: rule.words(on), ...(button && ofTheWindow(on) ? { button, label: labelOf(button) } : {}) };
}, true);
addEventListener("pointerup", (event) => {
  const on = event.target;
  if (eats || !down || !(on instanceof Element) || !ofTheWindow(on) || !changed(on)) return;
  // The button lets go of the press, and what follows it (`click`) is eaten below.
  down.on.dispatchEvent(new PointerEvent("pointercancel", { bubbles: true, pointerId: event.pointerId, pointerType: event.pointerType }));
  eats = true;
  const why: Why = turned() ? { says: "It says something else now. Nothing was done" } : rule.why(on);
  // The second half of a double press is no press on the new words.
  if (turned()) hold(pressed, "Too soon. Press again", SIGHT);
  tell(why.says, event.clientX, event.clientY, on, why.go);
}, true);
for (const kind of ["pointerdown", "mousedown", "pointerup", "mouseup", "click"] as const) addEventListener(kind, (event) => {
  // A click a key or a script makes has no place.
  if (!eats || (kind === "click" && (event as MouseEvent).detail === 0)) return;
  event.preventDefault();
  event.stopImmediatePropagation();
  if (kind === "click") eats = false;
}, true);
// By key it is the same rule, in the press itself. A key that was refused stays refused until it is let go: a repeat is no new
// press, and nor is one that goes on over something else than it began on (143).
const refused = new Set<string>();
let began: { key: string; on: EventTarget | null } | null = null;
/** The click that a counted key makes by itself. */
let own: { on: Element; until: number } | null = null;
const stop = (event: Event) => { event.preventDefault(); event.stopImmediatePropagation(); };
addEventListener("keydown", (event) => {
  const { key } = event, at = event.target as Element;
  if (key !== "Enter" && key !== " ") return;
  const field = at.matches("textarea, input:not([type=checkbox], [type=radio])");
  if (field && (key === " " || event.shiftKey || event.isComposing || at.closest(".n-term"))) { refused.delete(key); return; }
  // Return in a field of an ask is a press on its yes.
  const on = field ? rule.sends(at) : at;
  if (event.repeat) { if (began?.key === key && began.on !== at) refused.add(key); }
  else {
    began = { key, on: at };
    const no = on !== null && !settled(on);
    if (no) refused.add(key); else refused.delete(key);
    down = no || field ? null : { on: at, words: rule.words(at) };
    if (no) tellAt(rule.why(on), on);
  }
  if (refused.has(key)) return stop(event);
  own = { on: at, until: event.timeStamp + 500 };
}, true);
addEventListener("keyup", (event) => {
  if (!event.isTrusted || (event.key !== "Enter" && event.key !== " ")) return;
  const on = event.target as Element;
  if (refused.delete(event.key)) return stop(event);
  if (down && changed(on)) {
    stop(event);
    tellAt(rule.why(on), on);
    // Let go beside the button: that ends its press and does nothing.
    document.body.dispatchEvent(new KeyboardEvent("keyup", { key: event.key, code: event.code, bubbles: true }));
  } else own = { on, until: event.timeStamp + 500 };
  down = null;
}, true);
// A press an aid makes has no pointer and no key, and obeys the same time.
addEventListener("click", (event) => {
  if (event.detail !== 0) return;
  const on = event.target as Element;
  if (own && event.timeStamp < own.until && (own.on.contains(on) || on.contains(own.on))) { own = null; return; }
  if (settled(on)) return;
  stop(event);
  tellAt(rule.why(on), on);
}, true);

// ---- Back to where the keyboard was --------------------------------------------------------------
const WORK = ".n-term, .n-settings, .w-tabs, [aria-label='Navigation']";
let last: HTMLElement | null = null;
addEventListener("focusin", (event) => { if ((event.target as Element).closest?.(WORK)) last = event.target as HTMLElement; }, true);

/** An answer that takes the keyboard brings its whole card with it, so that what it answers is in sight. */
addEventListener("focusin", (event) => {
  const on = event.target as Element, card = byKey && on.closest?.(".w-answers") ? on.closest<HTMLElement>("[data-ask]") : null, list = card?.closest(".n-asks");
  if (card && list && card.offsetHeight <= list.clientHeight - 8) card.scrollIntoView({ block: "nearest" });
});
/** The next ask has the keyboard out of sight, for a hand answered the last one: the first key brings it in. */
addEventListener("keydown", (event) => {
  const on = document.activeElement, list = on?.matches("[data-ask]") ? on.closest(".n-asks") : null;
  if (!list || event.metaKey || event.ctrlKey) return;
  const at = on!.getBoundingClientRect(), view = list.getBoundingClientRect();
  if (at.top > view.bottom - 24 || at.bottom < view.top + 24) { on!.scrollIntoView({ block: "nearest" }); event.preventDefault(); event.stopPropagation(); }
}, true);
/** Where the pointer is now. */
export const pointerAt = () => pointer;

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
  // What gets the keyboard comes into view, always. A terminal scrolls itself.
  if (!to.matches("[data-ask], [data-ghost]") || !list) { to.focus({ preventScroll: true }); if (!to.closest(".n-term")) to.scrollIntoView({ block: "nearest" }); return; }
  to.focus({ preventScroll: true });
  // By the pointer the picture stays: another answer must not come under the hand (attack 45). What asks to be shown scrolls itself.
  if (!byKey) return;
  to.scrollIntoView({ block: to.offsetHeight > list.clientHeight - 24 ? "start" : "nearest" });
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
export function goBack(answered = false, toList = false) {
  // A second hand-back, such as a card that closes after its last answer, does not end it early.
  if (answered) { fresh = performance.now() + SIGHT; byPurlis(); }
  // After an answer in the list the keyboard stands in the list, also when none is left: never in a terminal.
  if (answered && toList && !PLANTED) return keyTo(() => document.querySelector<HTMLElement>('[data-view="asks"] .n-asks') ?? document.querySelector<HTMLElement>('[data-view="asks"] button') ?? document.querySelector<HTMLElement>(".w-pane[data-front]"));
  // They typed in no terminal: then what is typed next is meant for none. The keyboard rests on the list.
  const terminal = last?.isConnected ? last.closest(".n-term") !== null : true;
  if (answered && terminal && !(typedIn?.isConnected && (typedIn === last || !last?.isConnected))) return keyTo(() => document.querySelector<HTMLElement>('[data-view="asks"] .n-asks') ?? document.querySelector<HTMLElement>(".w-pane[data-front]"));
  if (last?.isConnected && last.closest("[inert]") === null) return keyTo(() => (last?.isConnected ? last : null));
  if (last?.isConnected) { const to = last; return keyTo(() => (to.closest("[inert]") ? null : to)); }
  // At once where it can be: what is typed right after an answer is the terminal's.
  if (document.querySelector(FRONT)) return keyTo(() => document.querySelector<HTMLElement>(FRONT));
  toTerminal();
}
/** The old rule, for one/orders.mjs: the keyboard falls into a terminal between two asks, and a Return is sent there. */
export const PLANTED = new URLSearchParams(location.search).get("plant") === "fallsback";
/** ONE RULE FOR WHAT purlis DOES WITH THE KEYBOARD: a terminal that got it by purlis, not by the person, sends nothing until the person has
 *  pressed a key or the mouse in it after a pause. Letters are shown and not sent: words never go where nobody sent them. */
let coming = 0, guard: { on: Element; since: number } | null = null;
export const byPurlis = () => { coming = performance.now(); };
addEventListener("focusin", (event) => {
  const on = event.target as Element, here = on.closest(".n-term");
  if (!here) { guard = null; return; }
  if (coming > 0 && performance.now() - coming < 5000 && !PLANTED) guard = { on: here, since: performance.now() };
  coming = 0;
}, true);
addEventListener("pointerdown", (event) => { coming = 0; if (guard?.on.contains(event.target as Node)) guard = null; }, true);
addEventListener("keydown", (event) => {
  if (!guard || !guard.on.contains(event.target as Node) || ["Shift", "Meta", "Control", "Alt"].includes(event.key)) return;
  const paused = event.timeStamp - guard.since >= SIGHT;
  if (paused) guard = null;
  if (event.key !== "Enter" || event.isComposing || event.metaKey) return;
  event.preventDefault();
  event.stopImmediatePropagation();
  if (!event.repeat) tellAt("Not sent. The keyboard came to this chat by itself. Press Return again to send", event.target as Element);
}, true);

let dropping = false;
addEventListener("keydown", (event) => {
  const first = fresh > 0 && event.timeStamp < fresh;
  fresh = 0;
  if (!(event.target as Element).closest?.(".n-term")) {
    dropping = false;
    // However the keyboard comes to a terminal (an answer, a row, ⌘K), a second Enter right after the first is not its.
    if (event.key === "Enter" || (event.key === " " && (event.target as Element).closest?.("[data-ask], .n-ghost, .n-view, .n-asks"))) fresh = event.timeStamp + SIGHT;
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
export const firstOf = (on: Element | null | undefined) => on == null ? null : on.matches("button") ? (on as HTMLElement) : on.matches('[data-kind="stopped"]') ? on.querySelector<HTMLElement>("[data-yes]")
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
    if (!event.repeat) tellAt(over ? "This one is over. Escape goes back" : "Nothing is chosen. Press Tab first", on);
    return;
  }
  if (event.key.length === 1 && event.key !== " " && !on.matches("textarea, input")) tellAt("The keyboard is in this ask. Escape goes back", on);
}, true);
/** Nobody takes the keyboard out of the terminal but the person: these stay the window's there. */
export const ours = (event: KeyboardEvent) => (/Mac/.test(navigator.platform) ? event.metaKey : event.ctrlKey && event.shiftKey);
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
