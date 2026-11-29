// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A name cut at whole words, and a row's parts giving way** (#8116; design D8.8, C81; map
 * #7990): the pure half of `CutWords`. A name is drawn whole while it fits its box; otherwise as
 * many whole words as fit, then "…". No cut lands inside a word, and none ends ",…" or ";…".
 *
 * Nothing here reads layout. Every width comes from a {@link Measure}, the seam: `CutWords`
 * hands it the canvas's, which measures each text once in a font and keeps the answer, and a
 * unit hands it a fixed width a character.
 */

/** **How wide `text` is drawn in `font`** (a CSS `font` shorthand), in CSS pixels: the word
 *  cut's seam. */
export type Measure = (text: string, font: string) => number;

/** The mark a cut name ends on, U+2026. */
export const ELLIPSIS = "…";

/** What a cut never ends on before its "…": `,` `;` `:` `.` `–` `—`, CJK and fullwidth
 *  punctuation (`、` `。` `，` `；` `：` `！` `？`), a word's own `…`, and white space. */
const TRAILING = /[,;:.–—、。，；：！？…\s]+$/u;

/** A name as it is drawn in a box. */
export interface Cut {
  /** The words drawn: the whole name, whole words of it then "…", or its first word alone. */
  drawn: string;
  /** Whether any of the name is not drawn, or is drawn past the box's edge: its tooltip and
   *  its reader then carry it whole. */
  cut: boolean;
  /** Whether `drawn` is a first word wider than the box, drawn whole and clipped at its edge.
   *  A first word drawn alone, with no "…", is either this or one with no room for its "…". */
  clipped: boolean;
  /** How wide `drawn` is. */
  width: number;
}

/** A name's words, split at white space. */
const wordsOf = (name: string): string[] => name.trim().split(/\s+/u).filter(Boolean);

/**
 * **`name` cut to `room` px at a word**: whole while it fits; else the most whole words that fit
 * with "…" after them, their trailing punctuation trimmed; else its first word whole, clipped
 * where it is wider than the room.
 * Prefix widths only grow with the words in them, so the most that fit is found by halving, and
 * a measurer that keeps its answers is asked each text once however often the room changes.
 */
export function wordCut(name: string, room: number, measure: Measure, font: string): Cut {
  const width = measure(name, font);
  if (width <= room) return { drawn: name, cut: false, clipped: false, width };
  // MUTATION, reverted in the next commit (#8293 review): cut by characters, so the plays
  // that hold a cut to whole words are seen red in the stories run.
  for (let n = name.length - 1; n > 0; n--) {
    const text = `${name.slice(0, n)}${ELLIPSIS}`;
    const at = measure(text, font);
    if (at <= room) return { drawn: text, cut: true, clipped: false, width: at };
  }
  const words = wordsOf(name);
  const ellipsis = measure(ELLIPSIS, font);
  const kept = (count: number) => words.slice(0, count).join(" ").replace(TRAILING, "");
  const fitting = (count: number) => {
    const text = kept(count);
    const drawn = measure(text, font) + ellipsis;
    return drawn <= room ? drawn : undefined;
  };
  // The most words that fit with "…": at least one, fewer than all.
  let fits = 0;
  let drawnWidth = 0;
  for (let low = 1, high = words.length - 1; low <= high;) {
    const middle = (low + high) >> 1;
    const at = fitting(middle);
    if (at === undefined) high = middle - 1;
    else {
      fits = middle;
      drawnWidth = at;
      low = middle + 1;
    }
  }
  if (fits > 0) {
    // A cut that trims to nothing keeps no word: it is drawn as its first word, clipped.
    const text = kept(fits);
    if (text !== "")
      return { drawn: `${text}${ELLIPSIS}`, cut: true, clipped: false, width: drawnWidth };
  }
  // The first whole word is always drawn (D8.8): never "…" alone, which says nothing of the
  // name. Clipped at the box's edge only where it is wider than the box; either way the name is
  // cut, so its row says it whole in its tooltip, as its reader does.
  const first = words[0] ?? "";
  const firstWidth = measure(first, font);
  return { drawn: first, cut: true, clipped: firstWidth > room, width: firstWidth };
}

/**
 * **A row's parts, as C81 orders their giving way**: the trail's words go first, from its end,
 * then the repo tag, then the age, then the name, down to its first whole word and "…". The
 * pull request's number and the size never give way. What each part says is its row's (phase
 * 2's U1); this is the order alone.
 */
export interface RowParts {
  name: string;
  /** The pull request's number, drawn whole after the name. */
  number?: string;
  /** The trail's words, each drawn whole or not at all. */
  trail: readonly string[];
  /** The repo tag. */
  tag?: string;
  age?: string;
  size?: string;
  /** The room between two parts drawn side by side, in px. */
  gap: number;
  /** The font the parts other than the name are drawn in, where it is not the name's. */
  partFont?: string;
}

/** A row's parts as they are drawn at a width: the name cut, and only the parts that fit. */
export interface GivenWay {
  name: Cut;
  /** The room the other parts leave the name, in px: a row hands `CutWords` the rest as `less`. */
  nameRoom: number;
  number?: string;
  trail: readonly string[];
  tag?: string;
  age?: string;
  size?: string;
}

/**
 * **`parts` drawn in `room` px**, giving way in C81's order: with every part, the name whole, if
 * they fit; else with one trail word fewer, from the end, until none is left; then without the
 * repo tag; then without the age; and then the name cut to the room the rest leaves it. `room`
 * is the row's width less its own padding and mark, which are its row's to say.
 */
export function giveWay(parts: RowParts, room: number, measure: Measure, font: string): GivenWay {
  const { name, number, size, gap } = parts;
  const partFont = parts.partFont ?? font;
  const widthOf = (text: string | undefined) => (text === undefined ? 0 : measure(text, partFont));
  /** The room the parts other than the name take, with a gap before each. */
  const besides = (shown: readonly (string | undefined)[]) =>
    shown
      .filter((one): one is string => one !== undefined)
      .reduce((sum, one) => sum + gap + widthOf(one), 0);
  const nameWidth = measure(name, font);
  const drawnAs = (trail: readonly string[], tag?: string, age?: string): GivenWay | undefined => {
    const left = room - besides([number, ...trail, tag, age, size]);
    if (nameWidth > left) return undefined;
    return {
      name: { drawn: name, cut: false, clipped: false, width: nameWidth },
      nameRoom: left,
      number,
      trail,
      tag,
      age,
      size,
    };
  };
  for (let words = parts.trail.length; words >= 0; words--) {
    const whole = drawnAs(parts.trail.slice(0, words), parts.tag, parts.age);
    if (whole) return whole;
  }
  const withoutTag = drawnAs([], undefined, parts.age);
  if (withoutTag) return withoutTag;
  const left = room - besides([number, size]);
  return { name: wordCut(name, left, measure, font), nameRoom: left, number, trail: [], size };
}
