// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * Test-only, for stories: **a drawn name is cut at a word, in the real font** (#8116, D8.8,
 * C81). The checks `CutWords.stories` holds its names to, shared with K0's composed play
 * (`ChosenToConfirm.stories`), which holds a list's names and a confirm list's to them.
 */
import { expect, waitFor } from "storybook/test";
import { penFor } from "../../stories.testkit";
import { ELLIPSIS } from "./wordCut";

/** The punctuation trimmed: Latin, the dashes, CJK and fullwidth, and "…" itself. */
const PUNCTUATION = ",;:.–—、。，；：！？…";
const TRIMMED = new RegExp(`[${PUNCTUATION}\\s]$`, "u");
const TRAILING_PUNCTUATION = new RegExp(`[${PUNCTUATION}]+$`, "u");

/**
 * **Each drawn name inside `inside` is cut at a word, and fits its box in the real font**:
 * the whole name, its first word alone, or whole words of it then "…" with no trimmed
 * punctuation before it. Measured with the stories' pen, in the font each name is drawn in.
 */
export function expectCutAtWords(inside: HTMLElement, step: string): void {
  const faults: string[] = [];
  const names = inside.querySelectorAll<HTMLElement>('[data-part="cut-words"]');
  if (names.length === 0) throw new Error(`${step}: no name is drawn`);
  for (const name of names) {
    const whole = name.querySelector(".sr-only")?.textContent ?? "";
    const shown = name.querySelector<HTMLElement>('[aria-hidden="true"]');
    const drawn = shown?.textContent ?? "";
    const words = whole.split(" ");
    const clipped = name.dataset.clipped !== undefined;
    // Whatever is drawn fits its box, but a first word wider than the box, clipped at its edge.
    if (shown !== null && !clipped) {
      const width = penFor(shown).measureText(drawn).width;
      // Half a pixel is a rounding, not a cut (`drawnCut.ts`).
      if (width > name.clientWidth + 0.5)
        faults.push(`"${drawn}" takes ${width.toFixed(1)} px of ${name.clientWidth}`);
    }
    if (drawn === whole) continue;
    // A first word alone: wider than its box and clipped, or with no room for its "…".
    if (drawn === words[0]) {
      if (name.dataset.cut === undefined) faults.push(`"${drawn}" is cut but not said to be`);
      continue;
    }
    if (clipped) {
      faults.push(`"${drawn}" is clipped but is not "${words[0]}"`);
      continue;
    }
    if (!drawn.endsWith(ELLIPSIS)) {
      faults.push(`"${drawn}" is cut with no "…"`);
      continue;
    }
    const kept = drawn.slice(0, -ELLIPSIS.length);
    if (TRIMMED.test(kept)) faults.push(`"${drawn}" ends on punctuation`);
    const keptWords = kept.split(" ");
    const last = keptWords.length - 1;
    const atWords = keptWords.every((word, i) =>
      i < last ? word === words[i] : words[i]?.replace(TRAILING_PUNCTUATION, "") === word,
    );
    if (!atWords) faults.push(`"${drawn}" ends inside a word of "${whole}"`);
  }
  if (faults.length > 0) throw new Error(`${step}: ${faults.join("; ")}`);
}

/** **Every name in `inside` is drawn to its room**: its list's width and font are known. A room
 *  hears its width from its observer a frame after it is drawn. */
export async function untilFitted(inside: HTMLElement): Promise<void> {
  await waitFor(
    () => {
      const names = [...inside.querySelectorAll<HTMLElement>('[data-part="cut-words"]')];
      expect(names.length).toBeGreaterThan(0);
      expect(names.filter((one) => one.dataset.fitted === undefined)).toEqual([]);
    },
    { timeout: 3_000 },
  );
}
