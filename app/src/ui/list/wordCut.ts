// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A name cut at whole words, and a row's parts giving way** (#8116; design D8.8, C81; map
 * #7990): the pure half of `CutWords`. A name is drawn whole while it fits its box; otherwise as
 * many whole words as fit, then "…". No cut lands inside a word but a first word wider than its
 * box, which is cut by characters (D28.30), and none ends ",…" or ";…".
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
  /** The words drawn: the whole name, whole words of it then "…", its first word alone, or the
   *  start of a first word wider than the box then "…". Never empty. */
  drawn: string;
  /** Whether any of the name is not drawn, or is drawn past the box's edge: its tooltip and
   *  its reader then carry it whole. */
  cut: boolean;
  /** Whether `drawn` is wider than the box and clipped at its edge: only a first character and
   *  its "…" that the box cannot hold. */
  clipped: boolean;
  /** How wide `drawn` is. */
  width: number;
}

/** The grapheme segmenter, made the first time a word is cut by characters: most names never
 *  are, and a module that loads makes none. */
let segmenter: Intl.Segmenter | undefined;

/** A word's characters as a reader sees them: grapheme clusters, so a cut never splits an emoji
 *  from its modifier or a letter from its accent. */
const charactersOf = (word: string): string[] => {
  segmenter ??= new Intl.Segmenter(undefined, { granularity: "grapheme" });
  return Array.from(segmenter.segment(word), (one) => one.segment);
};

/** A name's words, split at white space. */
const wordsOf = (name: string): string[] => name.trim().split(/\s+/u).filter(Boolean);

/**
 * **`name` cut to `room` px at a word**: whole while it fits; else the most whole words that fit
 * with "…" after them, their trailing punctuation trimmed; else its first word whole where it
 * fits with no room for "…"; else as much of its first word as fits, by characters, then "…".
 * Prefix widths only grow with the words in them, so the most that fit is found by halving, and
 * a measurer that keeps its answers is asked each text once however often the room changes.
 */
export function wordCut(name: string, room: number, measure: Measure, font: string): Cut {
  const width = measure(name, font);
  if (width <= room) return { drawn: name, cut: false, clipped: false, width };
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
  // The first whole word is drawn where it fits (D8.8): never "…" alone, which says nothing of
  // the name. Either way the name is cut, so its row says it whole in its tooltip, as its reader
  // does.
  const first = words[0] ?? "";
  const firstWidth = measure(first, font);
  if (firstWidth <= room) return { drawn: first, cut: true, clipped: false, width: firstWidth };
  return characterCut(first, room, measure, font, ellipsis);
}

/**
 * **A first word wider than its box, cut by characters** (D28.30): as many of its characters as
 * fit with "…", its trailing punctuation trimmed, and never fewer than one, so a name is never
 * drawn empty. Clipped at the box's edge only where even one character and "…" do not fit.
 */
function characterCut(
  word: string,
  room: number,
  measure: Measure,
  font: string,
  ellipsis: number,
): Cut {
  const characters = charactersOf(word);
  const kept = (count: number) => {
    const text = characters.slice(0, count).join("");
    return text.replace(TRAILING, "") || characters[0];
  };
  // Prefix widths only grow with the characters in them: the most that fit, found by halving.
  let fits = 1;
  for (let low = 2, high = characters.length - 1; low <= high;) {
    const middle = (low + high) >> 1;
    if (measure(kept(middle), font) + ellipsis <= room) {
      fits = middle;
      low = middle + 1;
    } else high = middle - 1;
  }
  const text = kept(fits);
  const width = measure(text, font) + ellipsis;
  return { drawn: `${text}${ELLIPSIS}`, cut: true, clipped: width > room, width };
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
