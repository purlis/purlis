// PROTOTYPE (#10907), throwaway: never merged. Where the keyboard was before it went to an ask, and
// the way back: after the last answer, a time that ran out or a Stop it is never on nothing.
import { toTerminal } from "../whole/store";

/** The last press was a key's, so the keyboard goes on to the next ask; else it goes back. */
export let byKey = false;
addEventListener("keydown", () => { byKey = true; }, true);
addEventListener("pointerdown", () => { byKey = false; }, true);

const WORK = ".n-term, .n-settings, .w-tabs, [aria-label='Navigation']";
let last: HTMLElement | null = null;
addEventListener("focusin", (event) => { if ((event.target as Element).closest?.(WORK)) last = event.target as HTMLElement; }, true);

let mine = 0;
addEventListener("keydown", () => { mine += 1; }, true);
addEventListener("pointerdown", () => { mine += 1; }, true);
/** Asked for again until it is there or the person presses anything: what just closed may hand the
 *  keyboard back a moment later. */
export function keyTo(find: () => HTMLElement | null | undefined) {
  const now = ++mine;
  const go = () => { if (now === mine) { const to = find(); if (to && document.activeElement !== to) to.focus({ preventScroll: false }); } };
  go();
  for (const at of [16, 60, 160]) setTimeout(go, at);
}
export function goBack() {
  if (last?.isConnected && last.closest("[inert]") === null) return keyTo(() => (last?.isConnected ? last : null));
  if (last?.isConnected) { const to = last; return keyTo(() => (to.closest("[inert]") ? null : to)); }
  toTerminal();
}
/** An ask's first answer that is no Allow; its row, when it is closed. */
export const firstOf = (on: Element | null | undefined) => on == null ? null : on.matches("button") ? (on as HTMLElement)
  : on.querySelector<HTMLElement>("[data-no], [data-choices] button, .n-reply textarea") ?? on.querySelector<HTMLElement>(".w-answers button:not([data-yes]), button");
/** Nobody takes the keyboard out of the terminal but the person: these stay the window's there. */
export const ours = (event: KeyboardEvent) => event.key === "F6" || ((event.metaKey || event.ctrlKey) && (event.shiftKey ? "i" : "kj").includes(event.key.toLowerCase()));
