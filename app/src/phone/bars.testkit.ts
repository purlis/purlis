// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **How tall the phone's bars are drawn**, held to iOS's own (#10128): a bar thicker than the
 * native one around controls smaller than the native ones is what a person sees first. Used by
 * the phone's stories, which draw it in a browser; the safe area is never part of a bar's height.
 */

/** **The most each bar is tall**, in px at the default text size. */
export const NATIVE_BARS = {
  /** iOS's navigation bar, two lines in it or one. */
  "navigation bar": 44,
  /** The row of a chat's tabs: a finger's target and no more. */
  "chat tabs": 44,
  /** iOS's tab bar. */
  "tab bar": 49,
  /** The line over the composer, whose Stop reaches past it. */
  "status line": 32,
  /** The message box at one line: 17 px words in the tallest line a theme gives them (Purlis's
   *  1.55, 26.4 px), its room and its edge, 38.8 px. */
  composer: 39,
} as const;

type Bar = keyof typeof NATIVE_BARS;

/** The bars that keep their height at every text size, as iOS's do. */
const FIXED: readonly Bar[] = ["navigation bar", "chat tabs", "tab bar"];

const SELECTORS: Readonly<Record<Bar, string>> = {
  "navigation bar": ".phone-head",
  "chat tabs": '.phone-chat [data-scope="page-tabs"][data-part="list"]',
  "tab bar": '[data-scope="tab-bar"][data-part="bar"]',
  "status line": ".phone-doing",
  composer: '.phone-foot [data-composer][data-rows="1"]',
};

/** An element's height; a bar's is without its room for the safe area and its hairline. */
function heightOf(bar: Bar, one: HTMLElement): number {
  const { height } = one.getBoundingClientRect();
  if (bar === "status line" || bar === "composer") return height;
  const style = getComputedStyle(one);
  const outside = [
    style.paddingBlockStart,
    style.paddingBlockEnd,
    style.borderBlockStartWidth,
    style.borderBlockEndWidth,
  ];
  return outside.reduce((left, room) => left - parseFloat(room), height);
}

/** What a bar holds that is drawn past its edges: at a larger text it must not grow out of it. */
function pastItsBar(bar: Bar): string[] {
  const found: string[] = [];
  for (const one of document.querySelectorAll<HTMLElement>(SELECTORS[bar])) {
    const { top, bottom, height } = one.getBoundingClientRect();
    if (height === 0) continue;
    for (const held of one.querySelectorAll<HTMLElement>("svg, [data-part='count'], p, h2")) {
      const box = held.getBoundingClientRect();
      if (box.height > 0 && (box.top < top - 0.5 || box.bottom > bottom + 0.5))
        found.push(`${held.tagName.toLowerCase()} in the ${bar}`);
    }
  }
  return found;
}

/** Each bar drawn now, and its height in px to a tenth. */
function barHeights(): Partial<Record<Bar, number>> {
  const heights: Partial<Record<Bar, number>> = {};
  for (const bar of Object.keys(SELECTORS) as Bar[])
    for (const one of document.querySelectorAll<HTMLElement>(SELECTORS[bar]))
      if (one.getBoundingClientRect().height > 0)
        heights[bar] = Math.round(heightOf(bar, one) * 10) / 10;
  return heights;
}

/**
 * **The bars drawn now are no taller than iOS's**, and each of `bars` is drawn. At a text size
 * past the default (`isLarger`) only those that iOS does not grow are held. Nothing in those is
 * drawn past their edges. Throws naming every height, so one run says them all.
 */
export function expectNativeBars(bars: readonly Bar[], { isLarger = false } = {}): void {
  const heights = barHeights();
  const faults = bars.filter((bar) => {
    const height = heights[bar];
    if (height === undefined) return true;
    return (!isLarger || FIXED.includes(bar)) && height > NATIVE_BARS[bar] + 0.5;
  });
  const past = bars.filter((bar) => FIXED.includes(bar)).flatMap(pastItsBar);
  if (past.length > 0) throw new Error(`drawn past its bar: ${past.join(", ")}`);
  if (faults.length === 0) return;
  const said = bars.map(
    (bar) => `${bar} ${heights[bar] ?? "not drawn"} (at most ${NATIVE_BARS[bar]})`,
  );
  throw new Error(`${faults.join(", ")}: not native. Drawn: ${said.join(", ")}`);
}
