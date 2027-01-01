// PROTOTYPE (#10909), throwaway. One way back for the keyboard (attack 46): an act, a menu and a dialog give it back where it came from. The row; if it is
// gone, the next row; if the list is gone, the tab in front. Never to an agent's prompt, unless it came from there. And a menu has the keys from its press on.
import { homeInSettings } from "./layers";
const OVER = '[role="menu"], [role="dialog"], [role="alertdialog"], [role="listbox"]:not(.w-view *), .w-palette, .hm-typed, .one-bar, .wi, .w-result, .sf-settings';
const LIST = ':is([role="treegrid"], [role="grid"], [role="tree"], [role="listbox"])';
type Stood = { el: HTMLElement; view?: string; rows: string[]; /** The pane of finished work it stood in, and whether main was ahead then. */ work?: string; ahead?: boolean };
let stood: Stood | null = null;
const inView = (view: string, row: string) => `[data-view="${view}"] [data-row="${CSS.escape(row)}"]`;
function remember(on: Element | null, asRow = false) {
  if (!(on instanceof HTMLElement) || on === document.body || on.closest(OVER)) return;
  const view = on.closest<HTMLElement>("[data-view]"), row = on.closest<HTMLElement>("[data-row]"), id = row?.dataset.row;
  const all = view ? [...view.querySelectorAll<HTMLElement>("[data-row]")].map((one) => one.dataset.row!) : [], at = id === undefined ? -1 : all.indexOf(id);
  // Itself, then those under it, then those over it, the nearest first.
  stood = { el: asRow && row ? row : on, view: view?.dataset.view, rows: at < 0 ? [] : [...all.slice(at), ...all.slice(0, at).reverse()], work: on.closest(".fw") ? on.closest<HTMLElement>("[data-pane]")?.dataset.pane : undefined, ahead: on.closest(".fw")?.querySelector(".fw-ahead") != null };
}
addEventListener("focusin", (event) => remember(event.target as Element), true);
// A row's menu opened by the hand belongs to the row, though the keyboard was elsewhere.
addEventListener("contextmenu", (event) => remember(event.target as Element, true), true);
const there = (one: HTMLElement | null | undefined) => (one?.isConnected && one.getClientRects().length > 0 && !one.closest("[inert]") ? one : null);
/** Where the keyboard goes back to now. */
export function home(): HTMLElement | null {
  // Settings lies over the window: what closes over it goes back into it (attack 57).
  const settings = homeInSettings();
  if (settings) return settings;
  const on = stood;
  if (on) {
    // A merge made the next step: Push has just come, and that is where one goes on. After it, the page's own next button.
    const fw = on.work === undefined ? null : document.querySelector<HTMLElement>(`[data-pane="${CSS.escape(on.work)}"] .fw`), push = fw?.querySelector<HTMLElement>(".fw-ahead button");
    if (fw && push && !on.ahead) return push;
    if (fw && !there(on.el)) return push ?? fw.querySelector<HTMLElement>("[data-main]") ?? fw;
    const same = on.rows.length === 0 || on.el.closest<HTMLElement>("[data-row]")?.dataset.row === on.rows[0];
    if (there(on.el) && same) return on.el;
    for (const row of on.view ? on.rows : []) { const to = there(document.querySelector<HTMLElement>(inView(on.view!, row))); if (to) return to; }
    const list = on.view && document.querySelector<HTMLElement>(`[data-view="${on.view}"]`), to = list && there(list.querySelector<HTMLElement>(`${LIST} [tabindex="0"]`) ?? list.querySelector<HTMLElement>(`${LIST}, button`));
    if (to) return to;
  }
  return there(document.querySelector<HTMLElement>('.w-tabs [role="tab"][aria-selected="true"]')) ?? document.querySelector<HTMLElement>('[data-view="chats"] [tabindex="0"]');
}
/** An act made something new, and that is where one goes on: a new file's row. */
export const standAt = (view: string, row: string) => { stood = { el: document.body, view, rows: [row, ...(stood?.view === view ? stood.rows : [])] }; };

/** The row it goes back to is drawn: a list may draw a new one a few frames later, and its neighbour is not it. */
export const isDrawn = () => !stood?.view || stood.rows.length === 0 || there(document.querySelector<HTMLElement>(inView(stood.view, stood.rows[0]))) !== null;

// ---- A menu has the keys from the press that opens it ---------------------------------------------
const WAITS = 1500;
let opening = 0, fed = false, held: KeyboardEvent[] = [], timer = 0;
const menu = () => [...document.querySelectorAll<HTMLElement>('[role="menu"]')].at(-1);
const give = (on: Element, was: KeyboardEvent) => { for (const type of ["keydown", "keyup"]) on.dispatchEvent(new KeyboardEvent(type, { key: was.key, code: was.code, bubbles: true, cancelable: true })); };
function goes() {
  clearInterval(timer);
  timer = window.setInterval(() => {
    const open = menu(), on = document.activeElement; fed ||= open !== undefined;
    // The menu takes the keyboard itself first, and its first row a moment later. Then the keys go in one by one, each to the row the last one reached.
    if (open && on && open.contains(on) && on !== open) { const one = held.shift(); if (one) give(on, one); else { clearInterval(timer); opening = 0; } }
    else if (opening && !open && fed) { clearInterval(timer); opening = 0; held = []; }
    else if (performance.now() - opening > WAITS) { clearInterval(timer); opening = 0; held = []; }
  }, 16);
}
addEventListener("keydown", (event) => {
  if (!event.isTrusted || ["Shift", "Meta", "Control", "Alt"].includes(event.key)) return;
  const on = event.target as Element, asks = event.key === "ContextMenu" || (event.key === "F10" && event.shiftKey);
  if (opening) { event.preventDefault(); event.stopImmediatePropagation(); if (!asks) held.push(event); return; }
  const open = menu();
  if (open) {
    if (open.contains(on) || on.closest('[role="menu"]')) return;
    // A menu is open and the keyboard is not in it: the key is the menu's. Escape closes it.
    event.preventDefault(); event.stopImmediatePropagation();
    const first = open.querySelector<HTMLElement>('[role^="menuitem"]');
    if (event.key === "Escape") give(first ?? open, event); else first?.focus();
    return;
  }
  if (asks || ((event.key === "Enter" || event.key === " ") && on.matches('[aria-haspopup="menu"], [aria-haspopup="true"]'))) {
    // Only where a menu can come: a row, a tab, a pane's head, a button that has one.
    if (asks && !on.closest("[data-row], [role='row'], [role='tab'], [aria-haspopup]")) return;
    opening = performance.now(); fed = false; held = []; goes();
  }
}, true);
