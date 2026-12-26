// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Where a row stands in a list drawn as a tree** (#10100, #9915): how many steps in, and the
 * guides that pass it, worked out from the levels of the rows around it. A list's rows are flat to
 * React Aria and to the keyboard; only how they are drawn, and what each `textValue` says, tells
 * that one belongs to another.
 */

/** **The most steps in that are drawn**, as in the window's tree: a row past them keeps the last
 *  one, and says its level in words (`RowDepth`). At the accessibility text sizes it is two
 *  (`list.css`). */
export const LIST_STEPS = 4;

/** Where one row stands. */
export interface ListRowPlace {
  /** Its level: 1 at the list's start, 2 for a row that belongs to one of those, and so on. */
  level: number;
  /** The steps whose guide passes this row on its way to a later one, the first being 0. */
  through: readonly number[];
  /** Whether the row after it belongs to it, so a guide starts under its mark. */
  leads: boolean;
}

/**
 * **The place of each row**, from the level of each, in the order they are drawn. A guide runs
 * from a row down to the last row that belongs to it, and no further.
 */
export function placesOf(levels: readonly number[]): ListRowPlace[] {
  /** By step: whether a row further down still hangs on that step's guide. */
  const hangs: boolean[] = [];
  const places: ListRowPlace[] = [];
  for (const level of [...levels].reverse()) {
    const through: number[] = [];
    for (let step = 0; step < Math.min(level - 1, LIST_STEPS); step += 1)
      if (hangs[step]) through.push(step);
    places.push({ level, through, leads: level <= LIST_STEPS && hangs[level - 1] === true });
    // Above this row, only its own guide and those it passed on go on.
    hangs.length = Math.min(hangs.length, level - 1);
    if (level > 1) hangs[level - 2] = true;
  }
  return places.reverse();
}
