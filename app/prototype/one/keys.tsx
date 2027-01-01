// PROTOTYPE (#10909), throwaway. The window's keys: the app's own map (app/src/keys/registry.ts), in one place. On a
// Mac only ⌘ is the window's, so ⌃K and ⌃J stay the terminal's. And one Tab stop in each bar, head, list and
// strip, with the arrows inside it.
import { holds, topLayer } from "./layers";
import { SIGHT } from "./times";
import { hasBoth } from "../whole/finished";
import { doneByKey } from "../whole/Brought";
import { save } from "../whole/things";
import { useEffect } from "react";
import { actSaid, back, emptyTab, get, handled, listen, set, showEnd, showTab, tabOf, tabsOf, toggleEnd, toTerminal, frontOf, pinnedFirst, pinsOf, goWs, lowOpen, ends, type Side } from "../whole/store";
import { askFor } from "../whole/dialogs";
import { inWalk } from "../notices/Hand";
import { findInPane } from "../notices/Term";
import { byPurlis, keyTo, PLANTED } from "../notices/place";
import { stepText, usualText } from "../settings/two/text";

const mac = /Mac/.test(navigator.platform);
const $ = <T extends HTMLElement = HTMLElement>(css: string, on: ParentNode = document) => on.querySelector<T>(css);
const $$ = <T extends HTMLElement = HTMLElement>(css: string, on: ParentNode = document) => [...on.querySelectorAll<T>(css)];
const drawn = (one: HTMLElement) => one.getClientRects().length > 0 && one.closest("[inert]") === null;

// ---- F6: every region and every pane ------------------------------------------------------------------------
const REGIONS = ".w-title, .w-body > .w-bar, .w-view, .w-pane, .n-view, .sf-side, .sf-page, .w-status";
/** Where the keyboard lands in a region: never on an answer. */
const landIn = (region: HTMLElement) =>
  region.matches(".w-pane") ? $(".n-term textarea, .w-term", region) ?? region
  : region.dataset.view === "asks" ? $("[data-ask]", region) ?? $(".w-rest, .w-scopes button", region)
  : $('[role="row"][aria-current="true"], [role="row"][tabindex="0"]', region) ?? $$('input, button, a, [tabindex="0"]', region).find((one) => drawn(one) && one.tabIndex >= 0) ?? $$("button", region).find(drawn);
function step(by: 1 | -1) {
  const all = $$(REGIONS).filter(drawn).filter((one, _, every) => !every.some((two) => two !== one && two.contains(one) && !two.matches(".w-pane")));
  const at = all.findIndex((one) => one.contains(document.activeElement));
  for (let n = 1; n <= all.length; n++) {
    const to = landIn(all[(at + by * n + all.length * 2) % all.length]);
    if (to) { to.focus(); return; }
  }
}
/** Into a view that a key just showed. */
const into = (id: string) => keyTo(() => { const view = $(`.w-view[data-view="${id}"]`); return view && (id === "search" ? $("input", view) : null) || (view && ($('[role="row"][aria-current="true"], [role="row"]', view) ?? landIn(view))); });

/** To the pane that lies that way, as the app's ⌥⌘ and an arrow. */
function paneTo(key: string) {
  const here = $(`.w-pane[data-pane="${frontOf(get())}"]`)?.getBoundingClientRect();
  if (!here) return;
  const middle = (one: DOMRect) => [one.left + one.width / 2, one.top + one.height / 2];
  const [x, y] = middle(here);
  const to = $$(".w-pane").filter(drawn).map((one) => ({ one, box: one.getBoundingClientRect() })).filter(({ box }) =>
    key === "ArrowRight" ? box.left >= here.right - 2 : key === "ArrowLeft" ? box.right <= here.left + 2 : key === "ArrowDown" ? box.top >= here.bottom - 2 : box.bottom <= here.top + 2)
    .sort((a, b) => { const [p, q] = [middle(a.box), middle(b.box)]; return Math.hypot(p[0] - x, p[1] - y) - Math.hypot(q[0] - x, q[1] - y); })[0]?.one;
  if (to) keyTo(() => $(".n-term textarea, .w-term", to) ?? to);
}
const tabBy = (by: number) => {
  const s = get(), all = pinnedFirst(tabsOf(s)), at = all.findIndex((one) => one.id === tabOf(s)?.id);
  if (all.length > 1) { showTab(all[(at + by + all.length) % all.length].id); toTerminal(); }
};
const side = (which: Side) => { const shut = !get().shut[which]; set((s) => ({ shut: { ...s.shut, [which]: shut } })); for (const ms of [30, 160, 400]) setTimeout(() => { const on = document.activeElement; if (on === null || on === document.body || !drawn(on as HTMLElement)) toTerminal(); }, ms); };

/** The app's own test (`aModalIsUp`): under a question the window's keys do nothing. ⌘K's own field is no question. */
const MODAL = '[data-scope="dialog"][data-part="root"], [role="alertdialog"]';
/** When the question that is up came. A key meant for what was there before presses nothing in it. */
let modal: Element | null = null, cameAt = 0;
const LEAVES = /^(Cancel|Close|Done|Don't|Decide later|Keep|Go back|Not now)/;
export function useWindowKeys() {
  useEffect(() => {
    const look = new MutationObserver(() => { const now = $(MODAL); if (now !== modal) { modal = now; cameAt = performance.now(); } });
    look.observe(document.body, { childList: true, subtree: true });
    const early = (event: KeyboardEvent) => {
      const on = event.target as Element;
      if (modal === null || performance.now() - cameAt > SIGHT || !on.closest?.(MODAL) || on.matches("input:not([type=checkbox], [type=radio]), textarea")) return false;
      const button = on.closest("button");
      return event.key === " " || (event.key === "Enter" && button !== null && !LEAVES.test(button.textContent ?? ""));
    };
    const down = (event: KeyboardEvent) => {
      const { key, code, shiftKey: up, altKey: alt } = event;
      // Never held back: a person who cannot read a dialog needs it bigger.
      if ((mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey) && !alt && /^[=+\-0]$/.test(key)) {
        event.preventDefault(); event.stopImmediatePropagation();
        return key === "0" ? usualText() : stepText(key === "-" ? -1 : 1);
      }
      if ($(MODAL)) {
        if (early(event)) { event.preventDefault(); event.stopImmediatePropagation(); return undefined; }
        // F6 and ⌃Tab would leave the question; every key with ⌘ is the window's.
        if (key === "F6" || (key === "Tab" && event.ctrlKey) || ((mac ? event.metaKey : event.ctrlKey) && /^[kntpjbs,1-9]$/i.test(key))) { event.preventDefault(); event.stopImmediatePropagation(); }
        return undefined;
      }
      const low = key.toLowerCase(), top = topLayer();
      const cmd = mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
      const s = get();
      // A menu or a question that is no dialog of ours has the keys: no quick key opens a layer over it or changes what lies under it.
      if (holds(top) && top !== "way" && cmd && !/^[acvxz]$/.test(low)) { event.preventDefault(); event.stopImmediatePropagation(); return undefined; }
      // On the way in there is no window yet: none of its keys does anything, and no typed word goes astray.
      if (s.way) { if (cmd && /^[kntpjbsiw,1-9]$/.test(low) || key === "F6" || key === "F2") { event.preventDefault(); event.stopImmediatePropagation(); } return undefined; }
      const dialog = $('[role="dialog"], .w-scrim') !== null;
      const done = (act: () => void) => { event.preventDefault(); event.stopImmediatePropagation(); act(); };
      const view = (id: string, which: Side) => done(() => { showEnd(which, id); into(id); });
      if (key === "Tab" && event.ctrlKey && !event.metaKey) return done(() => step(up ? -1 : 1));
      // In a terminal F6 is the program's. ⌃Tab leaves it.
      if (key === "F6" && (event.target as Element).closest(".n-term")) return undefined;
      if (key === "F6" && !dialog) return done(() => step(up ? -1 : 1));
      if (key === "F2" && !(event.target as Element).closest('[role="row"], [role="tab"], .n-term, input, textarea')) return done(() => set({ palette: !s.palette }));
      if (event.ctrlKey && !event.metaKey && up && low === "g" && !dialog) return view("repos", "left");
      if (!cmd) return undefined;
      if (low === "k" && !up && !alt) return done(() => set({ palette: !s.palette }));
      if (code === "KeyP" && alt && !up && (!dialog || s.allWs) && !s.palette) return done(() => set({ allWs: !s.allWs }));
      if (code === "KeyP" && !up && !alt && !dialog) return done(() => set({ palette: true, among: "places" }));
      if (dialog) return undefined;
      // Under Settings nothing behind it answers but Asks.
      if ($(".sf-settings") && (code === "KeyB" || (!up && low === "j") || (up && /^[cefd]$/.test(low)))) return done(() => undefined);
      if (alt && key.startsWith("Arrow")) return done(() => paneTo(key));
      if (code === "KeyB" && !up) return done(() => side(alt ? "right" : "left"));
      if (alt) return undefined;
      if (!up && low === "s") return done(() => { const id = frontOf(s); if (id) save(id); });
      if (up && low === "i") return done(inWalk);
      if (up && low === "c") return view("chats", "left");
      if (up && low === "e") return view("explorer", "left");
      if (up && low === "f") return view("search", "left");
      if (up && low === "d") return done(() => { const id = (event.target as Element).closest<HTMLElement>('[data-view="chats"] [data-row]')?.dataset.row ?? frontOf(s); if (id === undefined) return; if (id === frontOf(s) && hasBoth(s, id)) doneByKey(id); else handled(id); });
      if (up && (code === "BracketRight" || code === "BracketLeft")) return done(() => tabBy(code === "BracketRight" ? 1 : -1));
      if (up) return undefined;
      if (low === "j") return done(() => {
        const which: Side = document.activeElement?.closest('[aria-label="Attention"]') ? "right" : "left";
        if (ends.on) toggleEnd(which);
        const open = ends.on && lowOpen(get(), which, ends.tall);
        const id = get()[which].low;
        if (open && id) into(id); else toTerminal();
      });
      // The last act that can be undone, unless one writes: a field and a terminal have their own.
      if (low === "z" && s.result?.undo && !(event.target as Element).closest("input, textarea, .n-term, .w-term, .cm-content")) return done(() => { set({ ...s.result!.undo, result: null }); toTerminal(); });
      if (low === "f") return done(findInPane);
      if (low === "n") return done(() => askFor({ is: "start" }));
      if (low === "t") return done(emptyTab);
      if (/^[1-9]$/.test(key)) return done(() => { const to = pinsOf(s)[Number(key) - 1]; if (to) { goWs(to); toTerminal(); } });
      return undefined;
    };
    addEventListener("keydown", down, true);
    return () => { look.disconnect(); removeEventListener("keydown", down, true); };
  }, []);
}

// ---- One Tab stop each -----------------------------------------------------------------------------------------
/** What is one stop, and whether its arrows go up and down too. */
const GROUPS = ".w-title, .w-body > .w-bar, .w-head, .w-line, .w-tabs, .w-pane-head, .n-area, .w-status, .n-view > header, .n-view > footer, .one-away";
const STOPS = 'button, a[href], [role="tab"], [role="radio"], [data-ask], [data-ghost]';
const typing = (one: Element) => one.matches("input, textarea, select, [role=textbox]");
/** The last stop used in each group, so Tab comes back to where the person was. */
const last = new WeakMap<Element, Element>();
const stopsOf = (group: HTMLElement) => $$(STOPS, group).filter((one) => drawn(one) && one.closest(GROUPS) === group && !one.closest('[role="menu"], [role="dialog"]'));
function arrange() {
  for (const group of $$(GROUPS)) {
    const all = stopsOf(group);
    if (all.length === 0) continue;
    const list = group.matches(".n-area");
    const kept = last.get(group);
    const now = all.find((one) => one === document.activeElement) ?? all.find((one) => one === kept)
      ?? (list ? all.find((one) => one.matches("[data-ask]")) : all.find((one) => one.matches('[aria-selected="true"], [aria-current], [aria-pressed="true"]')) ?? /* A question's harmless answer first, in the view as on the card. */ all.find((one) => one.closest("[data-no]"))) ?? all[0];
    for (const one of all) { const to = one === now || (one.matches("button") && one.closest("[data-ghost]")) ? 0 : -1; if (one.tabIndex !== to || !one.hasAttribute("tabindex")) one.tabIndex = to; }
  }
}
/** Every pane's edge, tree and list keeps React Aria's own arrows; → on an open row goes to what is under it. */
function inTree(event: KeyboardEvent, on: HTMLElement) {
  const row = on.closest<HTMLElement>('[role="treegrid"] [role="row"]');
  if (!row || on !== row || event.key !== "ArrowRight" || event.metaKey || event.altKey) return false;
  if (row.getAttribute("aria-expanded") === "false") return false;
  const all = $$('[role="row"]', row.closest<HTMLElement>('[role="treegrid"]')!);
  const next = all[all.indexOf(row) + 1];
  if (row.getAttribute("aria-expanded") === "true" && next && Number(next.getAttribute("aria-level")) > Number(row.getAttribute("aria-level"))) next.focus();
  return true;
}
export function useStops() {
  useEffect(() => {
    let at = 0;
    const soon = () => { cancelAnimationFrame(at); at = requestAnimationFrame(arrange); };
    const seen = new MutationObserver(soon);
    seen.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["tabindex", "aria-selected", "aria-current", "aria-pressed", "disabled", "hidden"] });
    const inn = (event: FocusEvent) => {
      const on = (event.target as Element).closest?.(STOPS), group = on?.closest(GROUPS);
      if (on && group) { last.set(group, on); soon(); }
    };
    const down = (event: KeyboardEvent) => {
      const on = event.target as HTMLElement;
      if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey || !on.closest || typing(on) || on.closest('[role="menu"], [role="listbox"], [role="dialog"], [role="separator"]')) return;
      if (inTree(event, on)) { event.preventDefault(); event.stopPropagation(); return; }
      const group = on.closest<HTMLElement>(GROUPS);
      if (!group || !event.key.startsWith("Arrow") && event.key !== "Home" && event.key !== "End") return;
      const list = group.matches(".n-area"), down_ = group.matches(".w-bar, .one-away");
      const all = stopsOf(group), here = on.closest<HTMLElement>(STOPS);
      let to: HTMLElement | undefined;
      const by = event.key === "ArrowRight" || event.key === "ArrowDown" ? 1 : -1;
      const across = event.key === "ArrowLeft" || event.key === "ArrowRight";
      const column = across ? null : on.closest<HTMLElement>(".w-answers[data-choices]"), steps = column ? $$("button", column).filter(drawn) : [], next = steps[steps.indexOf(on.closest("button")!) + by];
      if (column && event.key.startsWith("Arrow") && next) to = next;
      else if (list && !across) {
        // Up and down go from ask to ask, onto the ask itself.
        const asks = all.filter((one) => one.matches("[data-ask], [data-ghost], .w-rest, .n-below button"));
        const mine = asks.findIndex((one) => one.contains(on));
        to = event.key === "Home" ? asks[0] : event.key === "End" ? asks.at(-1) : asks[Math.max(0, Math.min(asks.length - 1, mine + by))];
      } else if (list) {
        const ask = on.closest<HTMLElement>("[data-ask], [data-ghost]");
        const mine = ask ? all.filter((one) => one !== ask && ask.contains(one)) : [];
        if (ask?.matches("article, div") && mine.length > 0) to = on === ask ? (by > 0 ? mine[0] : undefined) : mine[mine.indexOf(here!) + by] ?? (by < 0 ? ask : undefined);
      } else if (across || down_) {
        // The strip may lay itself out anew under the arrows: the keyboard stays on the tab in front, never on nothing.
        if (group.matches(".w-tabs") && on.getAttribute("role") === "tab") { for (const ms of [40, 200]) setTimeout(() => { if (document.activeElement === document.body) $('.w-tabs [role="tab"][aria-selected="true"]')?.focus({ preventScroll: true }); }, ms); return; }
        to = event.key === "Home" ? all[0] : all[(all.indexOf(here!) + by + all.length) % all.length];
      } else if (event.key === "Home" || event.key === "End") to = event.key === "Home" ? all[0] : all.at(-1);
      else return;
      event.preventDefault();
      event.stopPropagation();
      if (to) { to.focus({ preventScroll: true }); to.scrollIntoView({ block: "nearest" }); }
    };
    arrange();
    addEventListener("focusin", inn, true);
    addEventListener("keydown", down, true);
    const off = listen(soon);
    return () => { cancelAnimationFrame(at); seen.disconnect(); off(); removeEventListener("focusin", inn, true); removeEventListener("keydown", down, true); };
  }, []);
}

/** After a press or a key that took its own place away (a list that closes, a name that was typed, a dialog), the keyboard goes
 *  back where it came from, never to nothing and never to a prompt. The one place where this is decided (146, S5). */
const settles = (event: Event) => {
  if (event instanceof KeyboardEvent && event.key !== "Enter" && event.key !== "Escape") return;
  const on = event.target;
  if (!(on instanceof Element) || on.closest(".one-bar") || !on.closest("button, a, input, textarea, [role]")) return;
  // Pressed in an ask, in the list: the keyboard goes on to the next ask, or stays in the list. On a busy Mac it stands nowhere for a while.
  const list = PLANTED ? null : on.closest('[data-view="asks"]'), ids = list ? $$("[data-ask]", list).map((one) => one.dataset.ask!) : [], at = ids.indexOf(on.closest<HTMLElement>("[data-ask]")?.dataset.ask ?? "");
  const then = [...ids.slice(at + 1), ...ids.slice(0, at + 1).reverse()];
  const look = (again: boolean) => {
    const s = get();
    if (s.dialog || s.way || s.palette || s.leaving || document.querySelector('[role="menu"], [role="dialog"], [role="alertdialog"]')) return;
    if (document.activeElement !== null && document.activeElement !== document.body) return;
    const view = list && $('[data-view="asks"]');
    if (view) return keyTo(() => then.map((id) => $(`[data-ask="${CSS.escape(id)}"]`, view)).find(Boolean) ?? $(".n-asks", view) ?? $("button", view));
    // The act has said where: its place may still be on its way, so this waits, and decides only if nothing came.
    if (!again && actSaid(event.timeStamp)) { setTimeout(() => look(true), 1700); return; }
    byPurlis();
    back();
  };
  setTimeout(() => look(false), 360);
};
addEventListener("click", settles, true);
addEventListener("keydown", settles, true);
