// PROTOTYPE (#10913), throwaway: never merged. The looks a prototype is shown in, by name.
import { themes } from "virtual:purlis-handed";
import { tintVariables, type Theme, type Token } from "../../src/theme/theme";

export const LOOKS = ["dark", "light", "dark-high-contrast", "light-high-contrast", "custom", "classic", "classic-light"] as const;
export type Look = (typeof LOOKS)[number];
export const lookOf = (asked: string | null): Look => LOOKS.find((one) => one === asked) ?? "dark";
export const isLight = (look: Look) => look.includes("light");

/** One made-up custom theme: square corners, lines between things, its own colours. It has not
 *  been through the core's theme check. */
function custom(): Theme {
  const own = structuredClone(themes.purlis.dark) as {
    name: string;
    values: Record<string, string>;
    geometry: Record<string, Record<string, string>>;
  };
  own.name = "Ledger (made up)";
  Object.assign(own.values, {
    "surface.deep": "#0c1210", "surface.base": "#0f1614", "surface.raised": "#141d1a", "surface.overlay": "#1b2622",
    "surface.hover": "#22302b", "control.base": "#1b2622", "control.hover": "#22302b", "list.selected": "#1f332c",
    "list.selected-edge": "#d9b45b", "accent.base": "#d9b45b", "focus.ring": "#d9b45b", "accent.fill": "#7a5d14",
    "accent.fill-hover": "#8a6a1a", "tree.guide": "#4d6259", "border.input": "#7d9188",
  });
  for (const density of Object.values(own.geometry))
    for (const name of Object.keys(density)) {
      if (/^--radius-(?!full)/.test(name) || name === "--panel-corner-radius" || name === "--window-gutter")
        density[name] = "0px";
      if (name === "--panel-border-width" || name === "--pane-border-width") density[name] = "1px";
    }
  return own as unknown as Theme;
}
/** Purlis Classic keeps the colours it names, and takes the new shapes (#10898). */
function classic(light: boolean): Theme {
  const [was, now] = [themes["purlis-classic"], themes.purlis].map((one) => one[light ? "light" : "dark"] as Theme);
  return { ...now, name: `${now.name} (classic)`, values: was.values, tint: was.tint } as Theme;
}
export const themeOf = (look: Look): Theme =>
  look === "custom" ? custom() : look.startsWith("classic") ? classic(isLight(look)) : (themes.purlis[look] as Theme);

/** `tokens` in a workspace's or a persona's colour. High contrast keeps the hue and its full colour, and moves
 *  only how light it is: the engine's own tint there turns green, sand and pink into one lavender. */
export function tinted(theme: Theme, colour: string | null | undefined, tokens: readonly Token[]): Record<string, string> {
  const look = (["dark-high-contrast", "light-high-contrast"] as const).find((one) => theme === themes.purlis[one]);
  // A mark on its own (a workspace's dot, a persona's square) has in light the colour it has in dark: there the engine
  // turned sand into the violet beside it.
  if (colour && theme === themes.purlis.light && tokens.length === 1) {
    const [[name, is]] = Object.entries(tintVariables(themes.purlis.dark as Theme, colour, tokens));
    return { [name]: `oklch(from ${is} 0.46 c h)` };
  }
  if (!look || !colour) return tintVariables(theme, colour, tokens);
  const light = look.startsWith("light");
  const plain = tintVariables(themes.purlis[light ? "light" : "dark"] as Theme, colour, tokens);
  const lit = /^--(accent-base|focus-ring|list-selected-edge)$/;
  return Object.fromEntries(Object.entries(plain).map(([name, is]) => [name, lit.test(name) ? `oklch(from ${is} ${light ? "min(l, 0.4)" : "max(l, 0.83)"} c h)` : is]));
}

/** Lays the calm layer on `to`, or takes it off. */
export function setCalm(on: boolean, look: Look, to: HTMLElement = document.documentElement): void {
  if (on) to.dataset.calm = isLight(look) ? "light" : "dark";
  else delete to.dataset.calm;
  to.toggleAttribute("data-own-theme", look === "custom" || look.startsWith("classic"));
  if (look.endsWith("high-contrast")) to.dataset.contrast = "more";
}
