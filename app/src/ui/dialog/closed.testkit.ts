// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * Test-only: **where the keyboard is once a dialog has closed** (R-591, R-460's L4 assertion,
 * #8118). For every dialog of the Repos view effort to hold itself to, in a story's `play` and
 * in a unit test alike.
 */
import { expect } from "storybook/test";

/**
 * **`focus_lands_on_a_named_element_after_every_dialog`**: the keyboard is on an element, never
 * the page, and the element has an accessible name a reader says. `step` names the close.
 */
export async function focusLandsOnANamedElement(step: string): Promise<void> {
  const at = document.activeElement;
  if (at === null || at === document.body || at === document.documentElement)
    throw new Error(`${step}: the keyboard is on the page, not on anything named`);
  try {
    await expect(at).toHaveAccessibleName();
  } catch {
    throw new Error(`${step}: the keyboard is on a ${at.localName} with no name`);
  }
}
