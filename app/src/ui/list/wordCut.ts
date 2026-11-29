// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** **How wide `text` is drawn in `font`**, in CSS pixels: the word cut's seam (#8116). */
export type Measure = (text: string, font: string) => number;

/** The mark a cut name ends on. */
export const ELLIPSIS = "…";

/** A name as it is drawn in a box. */
export interface Cut {
  drawn: string;
  cut: boolean;
  clipped: boolean;
  width: number;
}

/** Not built yet: cuts by characters (#8116's red). */
export function wordCut(name: string, room: number, measure: Measure, font: string): Cut {
  const width = measure(name, font);
  if (width <= room) return { drawn: name, cut: false, clipped: false, width };
  let n = name.length;
  while (n > 1 && measure(name.slice(0, n) + ELLIPSIS, font) > room) n--;
  return { drawn: name.slice(0, n) + ELLIPSIS, cut: true, clipped: false, width: room };
}

/** A row's parts, as C81 orders their giving way. */
export interface RowParts {
  name: string;
  number?: string;
  trail: readonly string[];
  tag?: string;
  age?: string;
  size?: string;
  gap: number;
}

/** A row's parts as they are drawn. */
export interface GivenWay {
  name: Cut;
  number?: string;
  trail: readonly string[];
  tag?: string;
  age?: string;
  size?: string;
}

/** Not built yet: nothing gives way (#8116's red). */
export function giveWay(parts: RowParts, room: number, measure: Measure, font: string): GivenWay {
  return { ...parts, name: wordCut(parts.name, room, measure, font) };
}
