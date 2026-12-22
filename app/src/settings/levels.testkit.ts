// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Settings' level switcher, as a window test reads it.** A level's name says what it edits
 * after the level ("Project purlis", "Workspace ide", #9999) while its segment draws the level
 * alone (#10161), so a test that asks which level is shown reads the level's id, the radio's
 * value, never its words. Only a test about the words themselves reads them: {@link levelLabels}
 * what each is called, {@link levelWords} what each draws. e2e has the same reader in
 * `e2e/settings.ts`.
 */

import { within } from "@testing-library/react";
import type { Level } from "./groups";

/** The switcher, the radio group named "Level", inside `where` (the whole page if not given). */
const switcher = (where: HTMLElement = document.body) =>
  within(where).getByRole("radiogroup", { name: "Level" });

const radios = (where?: HTMLElement) =>
  within(switcher(where)).getAllByRole("radio") as HTMLInputElement[];

/** The level shown: the checked radio's id, or `undefined` while none is checked. */
export const levelShown = (where?: HTMLElement): Level | undefined =>
  radios(where).find((one) => one.checked)?.value as Level | undefined;

/** The radio of the level `id`, to press or to ask whether it is checked or disabled. */
export function levelRadio(id: Level, where?: HTMLElement): HTMLInputElement {
  const radio = radios(where).find((one) => one.value === id);
  if (radio === undefined) throw new Error(`the switcher has no level ${id}`);
  return radio;
}

/** The words each level's segment draws, in order. */
export const levelWords = (where?: HTMLElement): string[] =>
  radios(where).map(
    (one) => one.closest("label")?.querySelector('[data-part="label"]')?.textContent ?? "",
  );

/** What each level is called, in order, as a screen reader says it. */
export const levelLabels = (where?: HTMLElement): string[] =>
  radios(where).map((one, at) => one.getAttribute("aria-label") ?? levelWords(where)[at] ?? "");
