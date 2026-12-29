// PROTOTYPE (#10913), throwaway: never merged. The looks a prototype is shown in, by name.
import { themes } from "virtual:purlis-handed";
import type { Theme } from "../../src/theme/theme";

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

/** Lays the calm layer on `to`, or takes it off. */
export function setCalm(on: boolean, look: Look, to: HTMLElement = document.documentElement): void {
  if (on) to.dataset.calm = isLight(look) ? "light" : "dark";
  else delete to.dataset.calm;
  to.toggleAttribute("data-own-theme", look === "custom" || look.startsWith("classic"));
  if (look.endsWith("high-contrast")) to.dataset.contrast = "more";
}
