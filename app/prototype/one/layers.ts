// PROTOTYPE (#10909), throwaway. One order of layers (attack 57). This list says what lies over what; the top one has the keyboard. When it goes, the keyboard
// goes back to the place it had in the one below, Escape speaks to the top one, and a quick key opens nothing while a question, a page of the way in or a
// menu is open. Imports nothing: every part of the window reads it.
export type Layer = "window" | "settings" | "way" | "dialog" | "palette" | "menu";
/** From the lowest to the highest. The card of an ask over its pane is no layer: one may leave it. */
const LAYERS: readonly [Layer, string][] = [
  ["window", ".w-window"],
  ["settings", ".sf-settings"],
  ["way", ".wi"],
  ["dialog", '[data-scope="dialog"][data-part="root"], [role="dialog"]:not(.w-palette, .w-palette *, .n-over), [role="alertdialog"]'],
  ["palette", ".w-palette"],
  ["menu", '[role="menu"]'],
];
const drawn = (css: string) => [...document.querySelectorAll(css)].some((one) => one.getClientRects().length > 0);
export const topLayer = (): Layer => [...LAYERS].reverse().find(([, css]) => drawn(css))?.[0] ?? "window";
/** What holds every quick key back. Command K's own list is no question: another quick key takes its place. */
export const holds = (layer: Layer) => layer === "way" || layer === "dialog" || layer === "menu";

// ---- The place the keyboard had in Settings ------------------------------------------------------
const pageIs = () => document.querySelector(".sf-page h1")?.textContent ?? "";
let inSettings: { el: HTMLElement; page: string } | null = null;
addEventListener("focusin", (event) => { const on = event.target; if (on instanceof HTMLElement && on.closest(".sf-settings")) inSettings = { el: on, page: pageIs() }; }, true);
/** The layer under what just closed is Settings: where it stood; on another page, its title. */
export function homeInSettings(): HTMLElement | null {
  if (!drawn(".sf-settings")) { inSettings = null; return null; }
  const had = inSettings;
  return had && had.page === pageIs() && had.el.isConnected && had.el.getClientRects().length > 0 ? had.el : document.querySelector<HTMLElement>(".sf-page h1");
}

// ---- Escape speaks to the top one ------------------------------------------------------------------
let atPress: Layer = "window", heard = false;
addEventListener("keydown", (event) => { if (event.key === "Escape") { atPress = topLayer(); heard = true; } }, true);
// The words of a button that has the keyboard are no layer, but the app's tooltip takes the whole key to put them away. So when the key comes up and no
// one here heard it go down, the layer under the words still has its Escape to get.
addEventListener("keyup", (event) => {
  if (event.key !== "Escape") return;
  const on = document.activeElement, eaten = !heard;
  heard = false;
  if (eaten && event.isTrusted && on && topLayer() !== "window") on.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", bubbles: true, cancelable: true }));
  heard = false;
}, true);
/** Settings closes also where the keyboard stands nowhere in it. Inside, its own Escape has gone first: a search, a name being typed. */
export const onLostEscape = (act: () => void) => addEventListener("keydown", (event) => {
  if (event.key === "Escape" && !event.defaultPrevented && atPress === "settings" && topLayer() === "settings" && (event.target as Element).closest(".sf-settings") === null) act();
});
